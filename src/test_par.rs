#[cfg(test)]
mod tests {
use std::collections::HashMap;
use crate::phext::*;

// Differential gate for the 0.6.7 parallel loader (ported from the
// sq-parallel-load prototype's suite): for every input, the parallel
// result (map or fault set) matches the sequential loader's semantics —
// parallel == sequential on every input where sequential is defined.


struct Rng(u64);
impl Rng {
  fn next(&mut self) -> u64 {
    self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    self.0 >> 11
  }
  fn below(&mut self, n: usize) -> usize {
    (self.next() % (n as u64)) as usize
  }
}

const BREAKS: [u8; 9] = [
  LIBRARY_BREAK_U8, SHELF_BREAK_U8, SERIES_BREAK_U8, COLLECTION_BREAK_U8,
  VOLUME_BREAK_U8, BOOK_BREAK_U8, CHAPTER_BREAK_U8, SECTION_BREAK_U8, SCROLL_BREAK_U8
];

/// Random phext: text runs interleaved with breaks of every rank, including
/// empty slots (consecutive breaks) and long scrolls.
fn random_phext(rng: &mut Rng, tokens: usize) -> Vec<u8> {
  let mut out: Vec<u8> = Vec::new();
  for _ in 0..tokens {
    match rng.below(10) {
      0..=5 => {
        let len = 1 + rng.below(40);
        for _ in 0..len {
          out.push(b'a' + (rng.below(26) as u8));
        }
      }
      6 => {
        let len = 200 + rng.below(2000);
        out.extend(std::iter::repeat(b'x').take(len));
      }
      _ => {
        out.push(BREAKS[rng.below(9)]);
      }
    }
  }
  out
}

fn as_plain(map: &FastMap<Coordinate, String>) -> HashMap<Coordinate, String> {
  map.iter().map(|(k, v)| (*k, v.clone())).collect()
}

fn digest(map: &HashMap<Coordinate, String>) -> (u64, usize, u64) {
  let mut keys: Vec<&Coordinate> = map.keys().collect();
  keys.sort();
  let mut h: u64 = 0xcbf29ce484222325;
  let mut total: u64 = 0;
  for k in keys {
    let v = &map[k];
    total += v.len() as u64;
    for part in [k.z.library, k.z.shelf, k.z.series, k.y.collection, k.y.volume,
                 k.y.book, k.x.chapter, k.x.section, k.x.scroll] {
      for b in part.to_le_bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
      }
    }
    for b in v.as_bytes() {
      h = (h ^ *b as u64).wrapping_mul(0x100000001b3);
    }
  }
  (h, map.len(), total)
}

#[test]
fn par_equals_sequential_property() {
  let mut rng = Rng(0xd1ff);
  for case in 0..60 {
    let tokens = 40 + rng.below(300);
    let data = random_phext(&mut rng, tokens);
    let text = std::str::from_utf8(&data).unwrap();
    let want = explode(text);
    for threshold in [1usize, 64, 4096, DEFAULT_LEAF_THRESHOLD, usize::MAX] {
      for workers in [0usize, 1, 2, 8] {
        let opts = LoadOptions { workers, leaf_threshold: threshold };
        let (got, faults) = explode_par(&data, &opts);
        assert!(faults.is_empty(), "case {} unexpected faults {:?}", case, faults);
        assert_eq!(as_plain(&got), want, "case {} threshold {} workers {}", case, threshold, workers);
      }
    }
    // explode_bytes and explode_into agree too
    let (bytes_map, faults) = explode_bytes(&data);
    assert!(faults.is_empty());
    assert_eq!(bytes_map, want, "explode_bytes case {}", case);
    let mut into: HashMap<Coordinate, String> = HashMap::new();
    explode_into(&mut into, text);
    assert_eq!(into, want, "explode_into case {}", case);
  }
}

#[test]
fn par_saturation_components_unbounded() {
  // 1001 scrolls in one section: component 1001 exists and is distinct
  let mut data: Vec<u8> = Vec::new();
  for i in 0..1001 {
    if i > 0 { data.push(SCROLL_BREAK_U8); }
    data.extend_from_slice(format!("s{}", i).as_bytes());
  }
  // 100001 sections: component 100001 survives (0.3.3 capped at 999)
  let mut big: Vec<u8> = Vec::new();
  for i in 0..100001usize {
    if i > 0 { big.push(SECTION_BREAK_U8); }
    big.push(b'x');
  }
  for (input, expect_len) in [(&data, 1001usize), (&big, 100001usize)] {
    let text = std::str::from_utf8(input).unwrap();
    let want = explode(text);
    assert_eq!(want.len(), expect_len);
    let (got, faults) = explode_par(input, &LoadOptions { workers: 4, leaf_threshold: 64 });
    assert!(faults.is_empty());
    assert_eq!(as_plain(&got), want);
  }
  let text = std::str::from_utf8(&data).unwrap();
  let map = explode(text);
  assert!(map.contains_key(&to_coordinate("1.1.1/1.1.1/1.1.1001")));
  let big_text = std::str::from_utf8(&big).unwrap();
  let big_map = explode(big_text);
  assert!(big_map.contains_key(&to_coordinate("1.1.1/1.1.1/1.100001.1")));
}

#[test]
fn par_law_of_ones_on_outputs() {
  let mut rng = Rng(0x1a0f);
  for _ in 0..30 {
    let data = random_phext(&mut rng, 200);
    let (got, _) = explode_par(&data, &LoadOptions { workers: 4, leaf_threshold: 16 });
    for coord in got.keys() {
      assert!(coord.validate_coordinate(), "zero component in {:?}", coord);
    }
  }
}

#[test]
fn par_order_independence() {
  let mut rng = Rng(0x0dd5);
  let data = random_phext(&mut rng, 3000);
  let text = std::str::from_utf8(&data).unwrap();
  let want = digest(&explode(text));
  for _ in 0..12 {
    let (got, faults) = explode_par(&data, &LoadOptions { workers: 8, leaf_threshold: 128 });
    assert!(faults.is_empty());
    assert_eq!(digest(&as_plain(&got)), want);
  }
}

#[test]
fn par_fault_isolation_names_frame_siblings_stand() {
  let mut data: Vec<u8> = Vec::new();
  data.extend_from_slice(b"good-one");
  data.push(LIBRARY_BREAK_U8);
  data.extend_from_slice(b"bad-");
  data.push(0xFF); // invalid UTF-8 in library 2
  data.push(LIBRARY_BREAK_U8);
  data.extend_from_slice(b"good-three");
  let opts = LoadOptions { workers: 2, leaf_threshold: 1 };
  let (map, faults) = explode_par(&data, &opts);
  assert_eq!(faults.len(), 1, "faults: {:?}", faults);
  assert_eq!(faults[0].frame, to_coordinate("2.1.1/1.1.1/1.1.1"));
  match &faults[0].kind {
    FaultKind::InvalidUtf8 { valid_up_to } => {
      assert_eq!(*valid_up_to, data.iter().position(|&b| b == 0xFF).unwrap());
    }
  }
  assert_eq!(map.get(&to_coordinate("1.1.1/1.1.1/1.1.1")).map(|s| s.as_str()), Some("good-one"));
  assert_eq!(map.get(&to_coordinate("3.1.1/1.1.1/1.1.1")).map(|s| s.as_str()), Some("good-three"));
  assert_eq!(map.len(), 2);
}

#[test]
fn par_index_ranges_reproduce_explode() {
  // two-level form: slicing the input with every index range == explode map
  let mut rng = Rng(0x1d1ce);
  for _ in 0..30 {
    let tokens = 40 + rng.below(300);
    let data = random_phext(&mut rng, tokens);
    let text = std::str::from_utf8(&data).unwrap();
    let want = explode(text);
    let (index, faults) = explode_par_index(&data, &LoadOptions { workers: 4, leaf_threshold: 32 });
    assert!(faults.is_empty());
    assert_eq!(index.len(), want.len());
    for (coord, range) in &index {
      assert_eq!(want.get(coord).map(|s| s.as_str()), Some(&text[range.clone()]));
    }
  }
}

#[test]
fn par_pool_cap_never_exceeds_two_x_cores() {
  // many-member, deep-hierarchy corpus: hundreds of leaf segments
  let mut data: Vec<u8> = Vec::new();
  for lib in 0..24 {
    if lib > 0 { data.push(LIBRARY_BREAK_U8); }
    for shelf in 0..4 {
      if shelf > 0 { data.push(SHELF_BREAK_U8); }
      for i in 0..40 {
        if i > 0 { data.push(SCROLL_BREAK_U8); }
        data.extend_from_slice(format!("payload {} {} {}", lib, shelf, i).as_bytes());
      }
    }
  }
  let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
  let cap = cores * MAX_POOL_FACTOR;
  let opts = LoadOptions { workers: 10_000, leaf_threshold: 64 };
  let (map, faults, report) = explode_par_with_report(&data, &opts);
  assert!(faults.is_empty());
  assert!(report.segments > 24, "expected many segments, got {}", report.segments);
  assert!(report.workers_used <= cap, "workers {} exceeded cap {}", report.workers_used, cap);
  assert!(report.max_in_flight <= cap, "in-flight {} exceeded cap {}", report.max_in_flight, cap);
  assert!(report.max_in_flight >= 1);
  let text = std::str::from_utf8(&data).unwrap();
  assert_eq!(as_plain(&map), explode(text));
  // floor case: a 1-worker pool is still correct
  let (map1, faults1, report1) = explode_par_with_report(
    &data, &LoadOptions { workers: 1, leaf_threshold: 64 });
  assert!(faults1.is_empty());
  assert_eq!(report1.workers_used, 1);
  assert_eq!(as_plain(&map1), explode(text));
}

#[test]
fn par_truncations_and_mutations_match_sequential() {
  // small corpus: truncate at every byte; valid prefixes must equal the
  // sequential map of the same prefix (faults only where UTF-8 breaks —
  // this corpus is pure ASCII, so truncations stay valid)
  let mut data: Vec<u8> = Vec::new();
  data.extend_from_slice(b"alpha");
  data.push(SCROLL_BREAK_U8);
  data.extend_from_slice(b"beta");
  data.push(SECTION_BREAK_U8);
  data.extend_from_slice(b"gamma");
  data.push(LIBRARY_BREAK_U8);
  data.extend_from_slice(b"delta");
  for cut in 0..=data.len() {
    let prefix = &data[..cut];
    let text = std::str::from_utf8(prefix).unwrap();
    let want = explode(text);
    let (got, faults) = explode_par(prefix, &LoadOptions { workers: 3, leaf_threshold: 4 });
    assert!(faults.is_empty(), "cut {}", cut);
    assert_eq!(as_plain(&got), want, "cut {}", cut);
  }
  // mutations: flip bytes to other break ranks / content; still valid UTF-8
  let mut rng = Rng(0xbeef);
  let base = random_phext(&mut rng, 400);
  for trial in 0..200 {
    let mut mutated = base.clone();
    let pos = rng.below(mutated.len());
    mutated[pos] = if trial % 3 == 0 { BREAKS[rng.below(9)] } else { b'z' };
    let text = std::str::from_utf8(&mutated).unwrap();
    let want = explode(text);
    let (got, faults) = explode_par(&mutated, &LoadOptions { workers: 4, leaf_threshold: 32 });
    assert!(faults.is_empty(), "trial {}", trial);
    assert_eq!(as_plain(&got), want, "trial {}", trial);
  }
}

#[test]
fn par_chain_framed_bytes_match_sequential() {
  // Chain framing (0x02 joins universes, 0x03 closes the chain) is the
  // layer above explode — Lumora's Friday.chain.phext is exactly this
  // shape (239 universes). To libphext the chain bytes inside one
  // universe are ordinary content, and after an SQ-style split each
  // universe is an ordinary phext. The differential must hold both ways.
  let mut u1: Vec<u8> = Vec::new();
  u1.extend_from_slice(b"seed scroll");
  u1.push(SCROLL_BREAK_U8);
  u1.extend_from_slice(b"phext-binary:1:base64\naGVsbG8=");
  u1.push(LIBRARY_BREAK_U8);
  u1.extend_from_slice(b"second library");
  let mut u2: Vec<u8> = Vec::new();
  u2.extend_from_slice(b"hop two");
  u2.push(SECTION_BREAK_U8);
  u2.extend_from_slice(b"hop two tail");
  let mut u3: Vec<u8> = Vec::new();
  u3.extend_from_slice(b"map scroll");
  let universes: Vec<&[u8]> = vec![&u1, &u2, &u3];
  let mut chain: Vec<u8> = Vec::new();
  for (i, u) in universes.iter().enumerate() {
    if i > 0 { chain.push(0x02); }
    chain.extend_from_slice(u);
  }
  chain.push(0x03);
  // whole chain bytes: 0x02 / 0x03 are content to the loaders
  let text = std::str::from_utf8(&chain).unwrap();
  let want = explode(text);
  for (workers, threshold) in [(1usize, 1usize), (4, 64), (8, 4096), (0, DEFAULT_LEAF_THRESHOLD)] {
    let (got, faults) = explode_par(&chain, &LoadOptions { workers, leaf_threshold: threshold });
    assert!(faults.is_empty(), "chain whole faults {:?}", faults);
    assert_eq!(as_plain(&got), want, "chain whole workers {} threshold {}", workers, threshold);
  }
  // per universe, after the SQ-style split on 0x02 (0x03 stripped)
  for (i, u) in universes.iter().enumerate() {
    let utext = std::str::from_utf8(u).unwrap();
    let uwant = explode(utext);
    for (workers, threshold) in [(1usize, 1usize), (4, 64), (2, DEFAULT_LEAF_THRESHOLD)] {
      let (got, faults) = explode_par(u, &LoadOptions { workers, leaf_threshold: threshold });
      assert!(faults.is_empty(), "universe {} faults {:?}", i, faults);
      assert_eq!(as_plain(&got), uwant, "universe {} workers {} threshold {}", i, workers, threshold);
    }
    let (bytes_map, faults) = explode_bytes(u);
    assert!(faults.is_empty());
    assert_eq!(bytes_map, uwant, "universe {} explode_bytes", i);
  }
}

#[test]
fn par_multiple_faults_all_named_siblings_byte_identical() {
  // Two corrupted segments in one input: both faults are named, in
  // byte order, and every surviving scroll is byte-identical to the
  // clean parse — a fault poisons only its own segment.
  let build = |bad2: u8, bad4: u8| -> Vec<u8> {
    let mut d: Vec<u8> = Vec::new();
    d.extend_from_slice(b"lib-one");
    d.push(LIBRARY_BREAK_U8);
    d.extend_from_slice(b"bad-");
    d.push(bad2);
    d.push(LIBRARY_BREAK_U8);
    d.extend_from_slice(b"lib-three");
    d.push(LIBRARY_BREAK_U8);
    d.extend_from_slice(b"bad-");
    d.push(bad4);
    d
  };
  let clean = build(b'x', b'y');
  let clean_text = std::str::from_utf8(&clean).unwrap();
  let clean_map = explode(clean_text);
  let data = build(0xFF, 0xFE);
  let (map, faults) = explode_par(&data, &LoadOptions { workers: 4, leaf_threshold: 1 });
  assert_eq!(faults.len(), 2, "faults: {:?}", faults);
  assert_eq!(faults[0].frame, to_coordinate("2.1.1/1.1.1/1.1.1"));
  assert_eq!(faults[1].frame, to_coordinate("4.1.1/1.1.1/1.1.1"));
  assert!(faults[0].byte_range.start < faults[1].byte_range.start, "faults in byte order");
  for fault in &faults {
    match &fault.kind {
      FaultKind::InvalidUtf8 { valid_up_to } => {
        assert!(data[*valid_up_to] == 0xFF || data[*valid_up_to] == 0xFE);
      }
    }
  }
  // survivors: exactly libraries 1 and 3, byte-identical to the clean parse
  assert_eq!(map.len(), 2);
  for (coord, text) in &map {
    assert_eq!(clean_map.get(coord), Some(text), "survivor at {:?} diverged", coord);
  }
  assert_eq!(map.get(&to_coordinate("1.1.1/1.1.1/1.1.1")).map(|s| s.as_str()), Some("lib-one"));
  assert_eq!(map.get(&to_coordinate("3.1.1/1.1.1/1.1.1")).map(|s| s.as_str()), Some("lib-three"));
}
}
