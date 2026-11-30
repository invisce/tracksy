import { mount } from 'svelte';
import '@fontsource-variable/outfit';
import './app.css';
import App from './App.svelte';

performance.mark('tracksy-mount-start');
mount(App, { target: document.getElementById('app')! });
performance.mark('tracksy-shell-mounted');

