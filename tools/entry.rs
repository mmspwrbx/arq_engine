#![no_std]
extern "C" {fn main(n:i32,argv:*const *const u8)->i32;fn exit(code:i32)->!;}
#[no_mangle]
pub unsafe extern "C" fn mainCRTStartup()->!{exit(main(0,core::ptr::null()))}
