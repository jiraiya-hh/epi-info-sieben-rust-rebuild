//! Times Fisher's exact test on the hardest MxN test tables.
use epi_stats::mxn::fisher_exact_limited;
use std::time::Instant;
fn main() {
    let tables: Vec<Vec<Vec<u64>>> = vec![
        vec![vec![7, 4, 9, 5], vec![10, 6, 11, 9], vec![2, 0, 0, 12], vec![2, 2, 7, 5]],
        vec![vec![9, 11, 11, 12], vec![12, 2, 10, 3], vec![4, 1, 3, 7], vec![0, 10, 4, 12]],
        vec![
            vec![3, 5, 3, 3, 1],
            vec![5, 3, 0, 6, 4],
            vec![3, 1, 4, 2, 3],
            vec![1, 5, 0, 3, 0],
            vec![2, 2, 4, 3, 5],
        ],
        vec![
            vec![1, 0, 4, 2, 6],
            vec![2, 5, 5, 1, 0],
            vec![3, 6, 2, 6, 3],
            vec![4, 0, 3, 4, 6],
            vec![5, 4, 4, 0, 0],
        ],
    ];
    for t in &tables {
        let s = Instant::now();
        let p = fisher_exact_limited(t, usize::MAX);
        println!("{:>8.2}s  p={:?}", s.elapsed().as_secs_f64(), p);
    }
}
