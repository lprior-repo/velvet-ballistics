use super::proves;

#[test]
fn loop_index_needs_both_bounds() {
    // Columns are [constant, k, i]. Premises express k <= 7, i <= k and i >= 0.
    let rows = [vec![7, -1, 0], vec![0, 1, -1], vec![0, 0, 1]];
    let sum = [(0, 1), (1, 1)];
    assert_eq!(proves(&[7, 0, -1], &rows, 1, &sum), Ok(()));
    assert_eq!(proves(&[0, 0, 1], &rows, 1, &[(2, 1)]), Ok(()));
    assert_eq!(proves(&[6, 0, -1], &rows, 1, &sum), Err("E_UNPROVED"));
    assert_eq!(proves(&[7, 0, -1], &rows, 1, &[(0, 1)]), Err("E_UNPROVED"));
    assert!(proves(&[0, 0, 1], &rows, 1, &sum).is_err());
}

#[test]
fn positive_scale_and_constant_slack() {
    let rows = [vec![-2, 2]];
    assert_eq!(proves(&[-1, 1], &rows, 2, &[(0, 1)]), Ok(()));
    assert_eq!(proves(&[0, 1], &rows, 2, &[(0, 1)]), Ok(()));
    assert!(proves(&[-2, 1], &rows, 2, &[(0, 1)]).is_err());
    assert!(proves(&[1, 1], &rows, 1, &[(0, 1)]).is_err());
    assert!(proves(&[1, -1], &rows, 1, &[(0, 1)]).is_err());
}

#[test]
fn constant_conclusions_and_impossible_cases() {
    assert_eq!(proves(&[0], &[], 1, &[]), Ok(()));
    assert_eq!(proves(&[3, 0], &[], 1, &[]), Ok(()));
    assert!(proves(&[-1], &[], 1, &[]).is_err());
    assert!(proves(&[0, 1], &[], 1, &[]).is_err());
    let rows = [vec![-1, 1], vec![0, -1]];
    assert_eq!(proves(&[-1, 0], &rows, 1, &[(0, 1), (1, 1)]), Ok(()));
}

#[test]
fn refuse_even_unused_malformed_rows() {
    assert!(proves(&[], &[], 1, &[]).is_err());
    for row in [vec![], vec![0], vec![0, 0, 0]] {
        assert!(proves(&[0, 0], &[vec![0, 0], row], 1, &[(0, 1)]).is_err());
    }
    assert!(proves(&[0; 66], &[], 1, &[]).is_err());
    assert!(proves(&[0], &vec![vec![0]; 257], 1, &[]).is_err());
}

#[test]
fn reject_noncanonical_and_out_of_range_witnesses() {
    let rows = [vec![0], vec![0]];
    assert!(proves(&[0], &rows, 0, &[]).is_err());
    for witness in [
        vec![(0, 0)],
        vec![(2, 1)],
        vec![(u32::MAX, 1)],
        vec![(0, 1), (0, 1)],
        vec![(1, 1), (0, 1)],
        vec![(0, 1); 257],
    ] {
        assert!(proves(&[0], &rows, 1, &witness).is_err());
    }
}

#[test]
fn exact_checked_products_at_full_capacity() {
    let weights: Vec<_> = (0..256).map(|i| (i, u32::MAX)).collect();
    let mut rows = vec![vec![i64::MAX; 65]; 128];
    rows.extend(vec![vec![-i64::MAX; 65]; 128]);
    assert_eq!(proves(&[0; 65], &rows, u32::MAX, &weights), Ok(()));
    let goal = [i64::MIN, i64::MAX, i64::MIN];
    let row = [goal.to_vec()];
    assert_eq!(proves(&goal, &row, u32::MAX, &[(0, u32::MAX)]), Ok(()));
}
