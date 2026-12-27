// Body after the generated function name. All five harts enter the normal
// startup code, but only BRISC executes the user's function.
(tile:u32,hart:u32,_:u32)->u32 {
    fn job __BODY__
    if hart!=0 {return 0;}
    let read=|a:usize| unsafe{(a as *const u32).read_volatile()};
    let write=|a:usize,v:u32|unsafe{(a as *mut u32).write_volatile(v)};
    let fence=||unsafe{core::arch::asm!("fence rw,rw",options(nostack))};
    let mut completed=read(0xb104);
    write(0xb108,1);
    loop {
        let published=read(0xb100);
        if published<completed || published>1024 {
            write(0xb104,u32::MAX);
            loop {core::hint::spin_loop()}
        }
        if published==completed {fence();continue;}
        fence();
        while completed<published {
            let i=completed as usize;
            if read(0xd000+8*i)!=0 {write(0xb104,u32::MAX);loop{core::hint::spin_loop()}}
            let input=read(0xc000+4*i);
            let result=job(tile,completed+1,input);
            write(0xd004+8*i,result);
            write(0xd000+8*i,completed+1);
            completed+=1;
            fence();
            write(0xb104,completed);
        }
    }
}
