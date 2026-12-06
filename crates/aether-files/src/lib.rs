use std::path::{Path,PathBuf};
#[derive(Debug,Clone)]pub struct DirEntry{pub path:PathBuf,pub name:String,pub is_dir:bool,pub size:u64}
pub fn list_dir(path:&Path)->aether_core::Result<Vec<DirEntry>>{let mut result=Vec::new();for item in std::fs::read_dir(path)?{let item=item?;let metadata=item.metadata()?;result.push(DirEntry{path:item.path(),name:item.file_name().to_string_lossy().into_owned(),is_dir:metadata.is_dir(),size:metadata.len()});}result.sort_by(|a,b|b.is_dir.cmp(&a.is_dir).then_with(||a.name.to_lowercase().cmp(&b.name.to_lowercase())));Ok(result)}
pub fn copy(src:&Path,dst:&Path)->aether_core::Result<u64>{Ok(std::fs::copy(src,dst)?)}
pub fn move_to(src:&Path,dst:&Path)->aether_core::Result<()>{std::fs::rename(src,dst)?;Ok(())}
pub fn rename(src:&Path,name:&str)->aether_core::Result<PathBuf>{let dst=src.with_file_name(name);std::fs::rename(src,&dst)?;Ok(dst)}
pub fn create_dir(path:&Path)->aether_core::Result<()>{std::fs::create_dir_all(path)?;Ok(())}
pub fn delete_permanently(path:&Path)->aether_core::Result<()>{if path.is_dir(){std::fs::remove_dir_all(path)?}else{std::fs::remove_file(path)?}Ok(())}
#[cfg(test)]mod tests{use super::*;#[test]fn operations(){let root=std::env::temp_dir().join(format!("aether-test-{}",std::process::id()));let _=std::fs::remove_dir_all(&root);create_dir(&root).unwrap();let a=root.join("a.txt");std::fs::write(&a,b"ok").unwrap();assert_eq!(list_dir(&root).unwrap().len(),1);let b=rename(&a,"b.txt").unwrap();assert!(b.exists());delete_permanently(&root).unwrap();}}
