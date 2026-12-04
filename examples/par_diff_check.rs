//! par_diff_check — real-corpus differential harness for libphext 0.6.7.
//!
//! For each input file, compares `explode_par` (several worker/threshold
//! shapes) and `explode_bytes` against the sequential `explode` oracle.
//! With `--chain`, the file is first split the way SQ splits chain
//! framing (universes joined by 0x02, closed by 0x03) and each universe
//! is checked separately, one at a time.
//!
//! Usage: par_diff_check [--chain] <file> [file...]
//! Exit code 0 iff every check passed (UTF-8-invalid inputs are reported
//! as SKIP — the sequential `&str` oracle is undefined there).

use libphext::phext::*;
use std::collections::HashMap;

fn plain(map: &FastMap<Coordinate, String>) -> HashMap<Coordinate, String> {
  map.iter().map(|(k, v)| (*k, v.clone())).collect()
}

fn check_bytes(label: &str, bytes: &[u8]) -> bool {
  let text = match std::str::from_utf8(bytes) {
    Ok(t) => t,
    Err(e) => {
      println!("SKIP {} ({} bytes): invalid UTF-8 at {} — sequential oracle undefined", label, bytes.len(), e.valid_up_to());
      return true;
    }
  };
  let want = explode(text);
  for (workers, threshold) in [(0usize, DEFAULT_LEAF_THRESHOLD), (4usize, 4096usize), (8, 64), (1, 1)] {
    let (got, faults) = explode_par(bytes, &LoadOptions { workers, leaf_threshold: threshold });
    if !faults.is_empty() {
      println!("FAIL {} workers={} threshold={}: unexpected faults {:?}", label, workers, threshold, faults);
      return false;
    }
    if plain(&got) != want {
      println!("FAIL {} workers={} threshold={}: map mismatch (par {} vs seq {})", label, workers, threshold, got.len(), want.len());
      return false;
    }
  }
  let (bytes_map, faults) = explode_bytes(bytes);
  if !faults.is_empty() || bytes_map != want {
    println!("FAIL {}: explode_bytes mismatch", label);
    return false;
  }
  println!("PASS {} ({} bytes, {} scrolls)", label, bytes.len(), want.len());
  true
}

fn main() {
  let args: Vec<String> = std::env::args().skip(1).collect();
  let chain_mode = args.iter().any(|a| a == "--chain");
  let files: Vec<&String> = args.iter().filter(|a| *a != "--chain").collect();
  if files.is_empty() {
    eprintln!("usage: par_diff_check [--chain] <file> [file...]");
    std::process::exit(2);
  }
  let mut ok = true;
  for path in files {
    let bytes = match std::fs::read(path) {
      Ok(b) => b,
      Err(e) => {
        println!("FAIL {}: read error {}", path, e);
        ok = false;
        continue;
      }
    };
    if chain_mode {
      // SQ chain framing: universes joined by 0x02, closed by 0x03.
      let mut universes: Vec<&[u8]> = bytes.split(|&b| b == 0x02).collect();
      if let Some(last) = universes.last_mut() {
        if last.last() == Some(&0x03) {
          *last = &last[..last.len() - 1];
        }
      }
      println!("CHAIN {}: {} universes, {} bytes", path, universes.len(), bytes.len());
      for (i, u) in universes.iter().enumerate() {
        if !check_bytes(&format!("{}#u{}", path, i + 1), u) {
          ok = false;
        }
      }
    } else {
      if !check_bytes(path, &bytes) {
        ok = false;
      }
    }
  }
  std::process::exit(if ok { 0 } else { 1 });
}
