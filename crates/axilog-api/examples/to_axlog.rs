//! `cargo run -p axilog-api --example to_axlog -- <in.zevtc> <out.axlog> [--results]`
//! Converts a log to `.axlog`; used by the Node SDK test to make its input.
//! With `--results`, the file also carries an `RSLT` section holding the parse results for
//! axibridge's default options (`STORED_DEFAULT_OPTS`), stamped with the output file name.
use axilog_api::results::{results_section, STORED_DEFAULT_OPTS};

fn main() {
    let mut a = std::env::args().skip(1);
    let (i, o) = (a.next().expect("input"), a.next().expect("output"));
    let with_results = match a.next().as_deref() {
        None => false,
        Some("--results") => true,
        Some(other) => panic!("unknown argument {other}"),
    };
    let z = std::fs::read(i).expect("read");
    let evtc = axilog_core::evtc::inflate_zevtc(&z).expect("inflate");
    let f = axlog_format::from_evtc_bytes(&evtc, axlog_format::Meta::default()).expect("convert");
    let mut out = axlog_format::write_axlog(&f).expect("write_axlog");
    if with_results {
        let name = std::path::Path::new(&o).file_name().and_then(|n| n.to_str()).expect("output file name");
        let data = results_section(&out, &STORED_DEFAULT_OPTS, name).expect("results_section");
        let section = axlog_format::Section { id: axlog_format::RSLT_ID, codec: axlog_format::Codec::Zstd, data };
        out = axlog_format::add_section(&out, &section).expect("add_section");
    }
    std::fs::write(o, out).expect("write");
}
