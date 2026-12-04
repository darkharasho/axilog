//! `cargo run -p axilog-api --example to_axlog -- <in.zevtc> <out.axlog>`
//! Converts a log to `.axlog`; used by the Node SDK test to make its input.
fn main() {
    let mut a = std::env::args().skip(1);
    let (i, o) = (a.next().expect("input"), a.next().expect("output"));
    let z = std::fs::read(i).expect("read");
    let evtc = axilog_core::evtc::inflate_zevtc(&z).expect("inflate");
    let f = axlog_format::from_evtc_bytes(&evtc, axlog_format::Meta::default()).expect("convert");
    std::fs::write(o, axlog_format::write_axlog(&f).expect("write_axlog")).expect("write");
}
