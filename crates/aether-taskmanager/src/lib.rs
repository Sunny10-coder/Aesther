use sysinfo::{Pid,ProcessesToUpdate,System};
#[derive(Debug,Clone)]pub struct ProcessInfo{pub pid:u32,pub parent:Option<u32>,pub name:String,pub cpu_percent:f32,pub memory_bytes:u64}
pub struct TaskManager{system:System}
impl TaskManager{pub fn new()->Self{Self{system:System::new_all()}}pub fn snapshot(&mut self)->Vec<ProcessInfo>{self.system.refresh_processes(ProcessesToUpdate::All,true);self.system.processes().iter().map(|(pid,p)|ProcessInfo{pid:pid.as_u32(),parent:p.parent().map(|x|x.as_u32()),name:p.name().to_string_lossy().into_owned(),cpu_percent:p.cpu_usage(),memory_bytes:p.memory()}).collect()}pub fn end_process(&mut self,pid:u32)->bool{self.system.process(Pid::from_u32(pid)).is_some_and(|p|p.kill())}pub fn memory(&mut self)->(u64,u64){self.system.refresh_memory();(self.system.used_memory(),self.system.total_memory())}}
impl Default for TaskManager{fn default()->Self{Self::new()}}
