use std::{collections::HashSet,path::PathBuf};

fn report(errors:&mut Vec<String>,message:String){
    if errors.len()<200{errors.push(message);}else if errors.len()==200{errors.push("Additional scan errors omitted".into());}
}

pub fn collect(roots:Vec<PathBuf>)->Result<(Vec<PathBuf>,Vec<String>),String>{
    if roots.len()>10_000{return Err("Select at most 10,000 files or folders".into());}
    let mut pending=roots;
    let mut files=Vec::new();let mut errors=Vec::new();let mut seen=HashSet::new();let mut scanned=pending.len();
    while let Some(path)=pending.pop(){
        let meta=match std::fs::symlink_metadata(&path){Ok(meta)=>meta,Err(e)=>{report(&mut errors,format!("{}: {e}",path.display()));continue;}};
        if meta.file_type().is_symlink(){report(&mut errors,format!("{}: symbolic links are skipped",path.display()));continue;}
        let canonical=match path.canonicalize(){Ok(path)=>path,Err(e)=>{report(&mut errors,format!("{}: {e}",path.display()));continue;}};
        if !seen.insert(canonical.clone()){continue;}
        if meta.is_dir(){
            match std::fs::read_dir(&canonical){
                Ok(entries)=>for entry in entries {
                    scanned+=1;
                    if scanned>100_000{return Err("Folder scan exceeds 100,000 entries. Import smaller folders.".into());}
                    match entry{Ok(entry)=>pending.push(entry.path()),Err(e)=>report(&mut errors,format!("{}: {e}",canonical.display()))}
                },
                Err(e)=>report(&mut errors,format!("{}: {e}",canonical.display()))
            }
        }else if meta.is_file()&&canonical.extension().is_some_and(|e|matches!(e.to_string_lossy().to_ascii_lowercase().as_str(),"flac"|"mp3"|"wav")){
            files.push(canonical);
            if files.len()>10_000{return Err("Folder contains more than 10,000 audio files. Import smaller folders.".into());}
        }
    }
    files.sort();
    Ok((files,errors))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn nested_folders_filter_formats_and_deduplicate_overlapping_selections(){
        let root=std::env::temp_dir().join(format!("tracksy-import-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("album/deep")).unwrap();
        for name in ["one.FLAC","album/two.mp3","album/deep/three.wav","album/cover.jpg"]{std::fs::write(root.join(name),[]).unwrap();}
        let result=collect(vec![root.clone(),root.join("album"),root.join("one.FLAC"),root.join("missing")]).unwrap();
        assert_eq!(result.0.len(),3);assert_eq!(result.1.len(),1);assert!(result.1[0].contains("missing"));
        let resolved=root.canonicalize().unwrap();
        let temp=std::env::temp_dir().canonicalize().unwrap();
        assert_eq!(resolved.parent(),Some(temp.as_path()));
        assert!(resolved.file_name().unwrap().to_string_lossy().starts_with("tracksy-import-"));
        std::fs::remove_dir_all(resolved).unwrap();
    }
    #[test]
    fn oversized_selection_fails_before_importing(){assert!(collect(vec![PathBuf::from("unused");10_001]).is_err());}
}
