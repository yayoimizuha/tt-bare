//! T03. Compare windowed FPU counters with an otherwise identical SFPU
//! loop. --long also crosses the 32-bit count range within one launch.
use std::time::Duration;
use tt_bare::{Device, Memory, Phase, Result, TILES, Tiles};
macro_rules! engine {
    ($name:ident, $enable:literal) => {
        #[tt_bare::tile]
        mod $name {
            #[trisc1]
            fn run(_:u32,job:u32)->u32 {
                use tt::perf::{Series,Event,wall_cycles};
                let reps=job&0xffff;
                let windows=job>>16;
                let mut dst=unsafe{tt::Dst::acquire()};
                let mut meter=Series::new([Event::SFPU,Event::MATRIX,Event::MATH]).unwrap();
                let mut error=0;
                let begin=wall_cycles();
                for _ in 0..windows {
                    for lane in 0..32 { for row in 0..6 {dst.write(row*2,lane,0x3f800000)}}
                    dst.publish();
                    let w=if $enable {Some(unsafe{meter.start()})} else {None};
                    for _ in 0..reps {
                        sfpu_loop!{
                            let x=load(0);let y=load(2);let a=load(4);let b=load(6);let c=load(8);let d=load(10);
                            auto(1024){a=mad(x,y,a);b=mad(x,y,b);c=mad(x,y,c);d=mad(x,y,d);};
                            store(4,a);store(6,b);store(8,c);store(10,d);
                        }
                    }
                    dst.wait();
                    if let Some(w)=w && let Err(e)=w.finish() {error=2+e as u32;break}
                }
                let end=wall_cycles();
                let [sfpu,matrix,math]=meter.counts();
                for (i,n) in [begin,end,meter.windows(),meter.cycles(),sfpu,matrix,math].into_iter().enumerate(){
                    unsafe{
                        (0x20000 as *mut u32).add(i*2).write_volatile(n as u32);
                        (0x20000 as *mut u32).add(i*2+1).write_volatile((n>>32) as u32);
                    }
                }
                if error!=0 { return error; }
                let n=1+reps*1024;
                let e=31-n.leading_zeros();
                let expected=((127+e)<<23)|((n<<(23-e))&0x7fffff);
                for lane in 0..32 {for row in 2..6 {
                    if dst.read(row*2,lane)!=expected{return 10}
                }}
                1
            }
        }
    }
}
engine!(bare, false);
engine!(metered, true);
fn main() -> Result<()> {
    let long = std::env::args().any(|v| v == "--long");
    let mut dev = Device::open()?;
    let tile = 0;
    let selected = Tiles::new([tile])?;
    let input = |r: u32, n: u32| [r | (n << 16); TILES];
    dev.start_update_trace(Duration::from_millis(3), 4096)?;
    println!(
        "trial,profile,reps,windows,wall_begin,wall_end,wall_cycles,cycles,sfpu,matrix,math,signal_wait_ns,host_ns"
    );
    let mut seen = 0;
    let mut total = 0u64;
    assert!(
        dev.measure_tensix::<()>(|_| Err(tt_bare::Error::other("cancel")))
            .is_err()
    );
    let ((),all)=dev.measure_tensix(|d|{
        let mut cases=vec![(1,16,9),(16,32,9),(1024,8,7)];
        if long {cases.push((1024,1025,1));}
        for (reps,windows,trials) in cases {
            for trial in 0..trials {
                for enabled in [trial%2==0,trial%2!=0] {
                    let (out,one)=d.measure_tensix(|d| {
                        let image=if enabled {metered_image()}else{bare_image()};
                        let mut p=unsafe{d.prepare_kernel(selected,image)?};
                        let args=input(reps,windows);
                        assert!(p.run_with_timeout(&args,Duration::ZERO).is_err());
                        p.run_with_timeout(&args,Duration::from_secs(12))
                    })?;
                    assert_eq!(one.launches,1);
                    assert_eq!(one.active,one.phases.signal+one.phases.wait);
                    let mut buf=[0;56];
                    unsafe{d.read_memory(Memory::L1(tile),0x20000,&mut buf)?;}
                    let [begin,end,n,cycles,sfpu,matrix,math]=buf.as_chunks::<8>().0.try_into().map(|a:[[u8;8];7]|a.map(u64::from_le_bytes)).unwrap();
                    let ticks=end.wrapping_sub(begin);
                    println!("{trial},{enabled},{reps},{windows},{begin},{end},{ticks},{cycles},{sfpu},{matrix},{math},{},{}",one.active.as_nanos(),one.host.as_nanos());
                    assert_eq!(out[tile],[0,0,0,1,0]);
                    let expected=u64::from(reps)*4106*u64::from(windows);
                    assert!(end>begin&&ticks>=expected);
                    if enabled {
                        assert_eq!(n,u64::from(windows));
                        assert_eq!((sfpu,matrix),(expected,0));
                        assert!(sfpu<=math&&math<=cycles&&cycles<=ticks);
                        total+=sfpu;
                    } else {
                        assert_eq!([n,cycles,sfpu,matrix,math],[0;5])
                    }
                    if windows>1024 {assert!(expected>u32::MAX as u64);}
                    seen+=1;
                }
            }
        }
        Ok(())
    })?;
    assert_eq!(seen, all.launches);
    assert_eq!(seen, all.preparations);
    assert_eq!(all.active, all.phases.signal + all.phases.wait);
    assert!(all.host >= all.elapsed && all.elapsed >= all.active);
    let trace = dev.finish_trace().unwrap();
    assert_eq!(trace.dropped, 0);
    for phase in [Phase::Before, Phase::After] {
        assert_eq!(
            trace.samples.iter().filter(|s| s.phase == phase).count(),
            seen
        );
    }
    eprintln!(
        "launches={seen} sfpu={total} active_ns={} elapsed_ns={} host_ns={} setup_ns={} release_ns={} status_ns={} reset_ns={} samples={} dropped={}",
        all.active.as_nanos(),
        all.elapsed.as_nanos(),
        all.host.as_nanos(),
        all.phases.setup.as_nanos(),
        all.phases.release.as_nanos(),
        all.phases.counters.as_nanos(),
        all.phases.reset.as_nanos(),
        trace.samples.len(),
        trace.dropped
    );
    eprintln!(
        "preparations={} code_ns={} argument_ns={} traffic_code={} traffic_arguments={} traffic_status={}",
        all.preparations,
        all.phases.code.as_nanos(),
        all.phases.arguments.as_nanos(),
        all.traffic.code,
        all.traffic.arguments,
        all.traffic.status
    );
    if let Some(path) = std::env::args().find_map(|s| s.strip_prefix("--trace=").map(str::to_owned))
    {
        std::fs::write(path, trace.csv()).unwrap();
    }
    dev.verify_idle(Tiles::ALL)
}
