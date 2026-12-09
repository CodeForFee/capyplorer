//! `cargo run --release -p cp-index --example bench -- [C:] [query...]`
//! Builds the index of a volume (MFT if elevated/service, else walker) and
//! times a few queries. This is the number to compare with Windows Search.

use cp_index::{Searcher, SortKey};
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let root = args.next().unwrap_or_else(|| "C:".into());
    let queries: Vec<String> = {
        let v: Vec<String> = args.collect();
        if v.is_empty() { vec!["a".into(), "report".into(), "*.dll".into(), "ext:jpg;png".into(), "~cfg".into()] } else { v }
    };

    let t = Instant::now();
    let (recs, source) = match cp_index::mft::enum_volume(&root) {
        Ok(r) => (Some(r), "mft"),
        Err(_) => match cp_index::pipe::request_enum(&root) {
            Ok(r) => (Some(r), "service"),
            Err(_) => (None, "walk"),
        },
    };
    let s = match recs {
        Some(r) => Searcher::with_index(&root, cp_index::from_records(&root, &r)),
        None => Searcher::walk_into(&format!("{root}\\")),
    };
    println!("built {root} from {source} in {:.2?}", t.elapsed());

    for q in &queries {
        let r = s.search(q, None, SortKey::Relevance, 0, 100);
        println!("{q:>14}: {:>9} matches  {:>8.2} ms  (incl. stat of top 100)", r.total, r.elapsed_ms);
    }
}
