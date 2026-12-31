#![no_std]
// Rust proc-macro DLLs use the loader's TLS directory and the system UCRT.
// They have no application main or static C++ constructors.
#[no_mangle]
pub extern "system" fn _DllMainCRTStartup(_: usize, _: u32, _: usize) -> i32 { 1 }
extern "C"{fn _crt_atexit(cb:extern "C" fn())->i32;}
#[no_mangle] pub unsafe extern "C" fn atexit(cb:extern "C" fn())->i32{_crt_atexit(cb)}
#[export_name="??_7type_info@@6B@"] pub static VTABLE:[usize;2]=[0;2];
#[no_mangle] pub static mut _tls_index:u32=0;
#[link_section=".tls"] static mut START:u8=0;
#[link_section=".tls$ZZZ"] static mut END:u8=0;
#[link_section=".CRT$XLA"] static CALLBACKS:usize=0;
#[link_section=".CRT$XLZ"] #[used] static LAST:usize=0;
#[repr(C)] pub struct Dir(*const u8,*const u8,*const u32,*const usize,u32,u32);
unsafe impl Sync for Dir{}
#[link_section=".rdata$T"] #[no_mangle] pub static _tls_used:Dir=Dir(&raw const START,&raw const END,&raw const _tls_index,(&CALLBACKS as *const usize).wrapping_add(1),0,0);
