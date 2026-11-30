use crossbeam_channel::Sender;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use crate::audio::AudioCommand;

#[cfg(target_os = "windows")]
use windows::core::{factory, HSTRING};
#[cfg(target_os = "windows")]
use windows::Foundation::TypedEventHandler;
#[cfg(target_os = "windows")]
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType,
    SystemMediaTransportControls, SystemMediaTransportControlsButton,
    SystemMediaTransportControlsButtonPressedEventArgs,
};
#[cfg(target_os = "windows")]
use windows::Win32::Foundation::HWND;
#[cfg(target_os = "windows")]
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaControlEvent {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    Seek(u64),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmtcPlaybackStatus {
    Playing,
    Paused,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SmtcMetadata {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover_url: Option<String>,
    pub duration_ms: u64,
}

/// Extracts Win32 HWND from raw-window-handle in Tauri v2
pub fn extract_hwnd(window: &impl HasWindowHandle) -> Option<isize> {
    if let Ok(handle) = window.window_handle() {
        if let RawWindowHandle::Win32(win32) = handle.as_raw() {
            return Some(win32.hwnd.get());
        }
    }
    None
}

/// Windows System Media Transport Controls (SMTC) integration.
#[derive(Clone)]
pub struct SmtcController {
    hwnd: Option<isize>,
    current_metadata: Arc<Mutex<SmtcMetadata>>,
    current_status: Arc<Mutex<(SmtcPlaybackStatus, u64)>>,
    cmd_tx: Option<Sender<AudioCommand>>,
    #[cfg(target_os = "windows")]
    winrt_controls: Arc<Mutex<Option<SystemMediaTransportControls>>>,
}

impl Default for SmtcController {
    fn default() -> Self {
        Self::new(None)
    }
}

impl SmtcController {
    pub fn new(hwnd: Option<isize>) -> Self {
        let mut controller = Self {
            hwnd,
            current_metadata: Arc::new(Mutex::new(SmtcMetadata::default())),
            current_status: Arc::new(Mutex::new((SmtcPlaybackStatus::Stopped, 0))),
            cmd_tx: None,
            #[cfg(target_os = "windows")]
            winrt_controls: Arc::new(Mutex::new(None)),
        };

        if let Some(h) = hwnd {
            controller.init_winrt(h);
        }

        controller
    }

    pub fn set_command_sender(&mut self, tx: Sender<AudioCommand>) {
        self.cmd_tx = Some(tx);
    }

    pub fn attach_hwnd(&mut self, hwnd: isize) {
        self.hwnd = Some(hwnd);
        self.init_winrt(hwnd);
    }

    pub fn hwnd(&self) -> Option<isize> {
        self.hwnd
    }

    #[cfg(target_os = "windows")]
    fn init_winrt(&mut self, hwnd: isize) {
        let result: windows::core::Result<SystemMediaTransportControls> = (|| unsafe {
            let interop: ISystemMediaTransportControlsInterop =
                factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
            let controls = interop.GetForWindow::<SystemMediaTransportControls>(HWND(hwnd as *mut core::ffi::c_void))?;
            controls.SetIsEnabled(true)?;
            controls.SetIsPlayEnabled(true)?;
            controls.SetIsPauseEnabled(true)?;
            controls.SetIsNextEnabled(true)?;
            controls.SetIsPreviousEnabled(true)?;
            controls.SetIsStopEnabled(true)?;
            Ok(controls)
        })();

        if let Ok(controls) = result {
            if let Some(ref tx) = self.cmd_tx {
                let sender = tx.clone();
                let _ = controls.ButtonPressed(&TypedEventHandler::new(
                    move |_sender, args: windows::core::Ref<'_, SystemMediaTransportControlsButtonPressedEventArgs>| {
                        if let Some(args) = args.as_ref() {
                            if let Ok(button) = args.Button() {
                                match button {
                                    SystemMediaTransportControlsButton::Play => {
                                        let _ = sender.send(AudioCommand::Play);
                                    }
                                    SystemMediaTransportControlsButton::Pause => {
                                        let _ = sender.send(AudioCommand::Pause);
                                    }
                                    SystemMediaTransportControlsButton::Next => {
                                        let _ = sender.send(AudioCommand::Next);
                                    }
                                    SystemMediaTransportControlsButton::Previous => {
                                        let _ = sender.send(AudioCommand::Prev);
                                    }
                                    SystemMediaTransportControlsButton::Stop => {
                                        let _ = sender.send(AudioCommand::Stop);
                                    }
                                    _ => {}
                                }
                            }
                        }
                        Ok(())
                    },
                ));
            }
            if let Ok(mut lock) = self.winrt_controls.lock() {
                *lock = Some(controls);
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    fn init_winrt(&mut self, _hwnd: isize) {}

    pub fn set_metadata(&self, metadata: SmtcMetadata) {
        if let Ok(mut meta) = self.current_metadata.lock() {
            *meta = metadata.clone();
        }

        #[cfg(target_os = "windows")]
        if let Ok(lock) = self.winrt_controls.lock() {
            if let Some(ref controls) = *lock {
                if let Ok(updater) = controls.DisplayUpdater() {
                    let _ = updater.SetType(MediaPlaybackType::Music);
                    if let Ok(music) = updater.MusicProperties() {
                        let _ = music.SetTitle(&HSTRING::from(&metadata.title));
                        let _ = music.SetArtist(&HSTRING::from(&metadata.artist));
                        let _ = music.SetAlbumTitle(&HSTRING::from(&metadata.album));
                    }
                    let _ = updater.Update();
                }
            }
        }
    }

    pub fn get_metadata(&self) -> SmtcMetadata {
        self.current_metadata
            .lock()
            .map(|m| m.clone())
            .unwrap_or_default()
    }

    pub fn set_playback_status(&self, status: SmtcPlaybackStatus, position_ms: u64) {
        if let Ok(mut st) = self.current_status.lock() {
            *st = (status.clone(), position_ms);
        }

        #[cfg(target_os = "windows")]
        if let Ok(lock) = self.winrt_controls.lock() {
            if let Some(ref controls) = *lock {
                let win_status = match status {
                    SmtcPlaybackStatus::Playing => MediaPlaybackStatus::Playing,
                    SmtcPlaybackStatus::Paused => MediaPlaybackStatus::Paused,
                    SmtcPlaybackStatus::Stopped => MediaPlaybackStatus::Stopped,
                };
                let _ = controls.SetPlaybackStatus(win_status);
            }
        }
    }

    pub fn get_playback_status(&self) -> (SmtcPlaybackStatus, u64) {
        self.current_status
            .lock()
            .map(|s| s.clone())
            .unwrap_or((SmtcPlaybackStatus::Stopped, 0))
    }

    pub fn handle_media_control_event(&self, event: MediaControlEvent) {
        if let Some(ref tx) = self.cmd_tx {
            match event {
                MediaControlEvent::Play => { let _ = tx.send(AudioCommand::Play); }
                MediaControlEvent::Pause => { let _ = tx.send(AudioCommand::Pause); }
                MediaControlEvent::Toggle => { let _ = tx.send(AudioCommand::Toggle); }
                MediaControlEvent::Next => { let _ = tx.send(AudioCommand::Next); }
                MediaControlEvent::Previous => { let _ = tx.send(AudioCommand::Prev); }
                MediaControlEvent::Stop => { let _ = tx.send(AudioCommand::Stop); }
                MediaControlEvent::Seek(pos) => { let _ = tx.send(AudioCommand::Seek(pos)); }
            }
        }
    }

    pub fn translate_app_command(cmd: u32) -> Option<MediaControlEvent> {
        const APPCOMMAND_MEDIA_NEXTTRACK: u32 = 11;
        const APPCOMMAND_MEDIA_PREVIOUSTRACK: u32 = 12;
        const APPCOMMAND_MEDIA_STOP: u32 = 13;
        const APPCOMMAND_MEDIA_PLAY_PAUSE: u32 = 14;
        const APPCOMMAND_MEDIA_PLAY: u32 = 46;
        const APPCOMMAND_MEDIA_PAUSE: u32 = 47;

        match cmd {
            APPCOMMAND_MEDIA_NEXTTRACK => Some(MediaControlEvent::Next),
            APPCOMMAND_MEDIA_PREVIOUSTRACK => Some(MediaControlEvent::Previous),
            APPCOMMAND_MEDIA_STOP => Some(MediaControlEvent::Stop),
            APPCOMMAND_MEDIA_PLAY_PAUSE => Some(MediaControlEvent::Toggle),
            APPCOMMAND_MEDIA_PLAY => Some(MediaControlEvent::Play),
            APPCOMMAND_MEDIA_PAUSE => Some(MediaControlEvent::Pause),
            _ => None,
        }
    }
}
