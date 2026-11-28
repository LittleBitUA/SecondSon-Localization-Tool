//! Stress / performance measurements on a synthetic project (100 000 segments) — a benchmark fixture,
//! not product data.  Run:  cargo test --release -p studio-logic --test perf -- --nocapture
use std::time::Instant;
use studio_logic::*;

fn seg(i: i64) -> NewSeg {
    let src = format!("This is test sentence number {} with the Conduit {} and some text to look at.", i, i % 97);
    let tgt = if i % 3 == 0 { format!("Це тестове речення номер {} з провідником {} і текстом для перегляду.", i, i % 97) } else { src.clone() };
    NewSeg { id: i, category: if i % 4 == 0 { "UI".into() } else { "Subtitle".into() }, keys: vec![format!("m_at_scene{}_{:05}_hro", i % 300, i)], source: vec![src], target: vec![tgt] }
}

#[test]
fn hundred_thousand_segments() {
    let n = 100_000i64;
    let dir = std::env::temp_dir().join(format!("ss-perf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("perf.ssproj");
    let segs: Vec<NewSeg> = (1..=n).map(seg).collect();

    let t = Instant::now();
    let mut db = Db::create(&path, &[], &segs).unwrap();
    let t_create = t.elapsed();

    let t = Instant::now();
    let page = db.query(&SegQuery { offset: 50_000, limit: 120, ..Default::default() }).unwrap();
    let t_page = t.elapsed();
    assert_eq!(page.total, n);

    let t = Instant::now();
    let f = db.query(&SegQuery { statuses: vec![status::UNTRANSLATED], offset: 20_000, limit: 120, ..Default::default() }).unwrap();
    let t_filter = t.elapsed();
    assert!(f.total > 60_000);

    let t = Instant::now();
    let s = db.query(&SegQuery { text: Some("ПРОВІДНИКОМ 42".into()), limit: 50, ..Default::default() }).unwrap();
    let t_text = t.elapsed();
    assert!(s.total > 0);

    let t = Instant::now();
    let pos = db.position(&SegQuery::default(), 77_777).unwrap();
    let t_pos = t.elapsed();
    assert_eq!(pos, Some(77_776));

    let t = Instant::now();
    for i in 0..200 {
        db.save(1000 + i, &SaveReq { target: Some(vec![format!("Правка {}", i)]), ..Default::default() }).unwrap();
    }
    let t_save = t.elapsed() / 200;

    let t = Instant::now();
    let all = db.all().unwrap();
    let t_all = t.elapsed();

    let t = Instant::now();
    let issues = qa::run_all(&all, &[], QaSettings::default(), &[]);
    let t_qa = t.elapsed();

    let t = Instant::now();
    let st = stats::compute(&db).unwrap();
    let t_stats = t.elapsed();
    assert_eq!(st.total, n);
    let t = Instant::now();
    let stf = stats::compute_fast(&db).unwrap();
    let t_stats_fast = t.elapsed();
    assert_eq!((stf.total, stf.translated), (st.total, st.translated));
    let t = Instant::now();
    let _p2 = db.query(&SegQuery { text: Some("провідником 4".into()), offset: 60, limit: 120, skip_total: true, ..Default::default() }).unwrap();
    let t_page_skip = t.elapsed();
    let t = Instant::now();
    let _p3 = db.query(&SegQuery { text: Some("провідником 4".into()), offset: 60, limit: 120, ..Default::default() }).unwrap();
    let t_page_count = t.elapsed();

    let t = Instant::now();
    let hits = search::run(&db, &SearchOpts { query: "провідником 9\\d".into(), regex: true, fields: vec!["target".into()], ..Default::default() }, &[]).unwrap();
    let t_search = t.elapsed();

    println!("\n=== 100 000 segments ===");
    println!("create DB            {:>9.1?}", t_create);
    println!("page of 120 (offset 50k) {:>5.1?}", t_page);
    println!("filtered page        {:>9.1?}", t_filter);
    println!("text search (LIKE)   {:>9.1?}", t_text);
    println!("row position         {:>9.1?}", t_pos);
    println!("save one segment     {:>9.1?}  (transaction + history)", t_save);
    println!("load all rows        {:>9.1?}", t_all);
    println!("QA over all ({} issues) {:>5.1?}", issues.len(), t_qa);
    println!("statistics (full)    {:>9.1?}", t_stats);
    println!("statistics (fast)    {:>9.1?}   <- after every save", t_stats_fast);
    println!("text-filter page with COUNT {:>6.1?}, without {:>6.1?}", t_page_count, t_page_skip);
    println!("regex search ({} hits) {:>6.1?}", hits.len(), t_search);
    assert!(t_page.as_millis() < 100 && t_text.as_millis() < 1500);
    let _ = std::fs::remove_dir_all(dir);
}
