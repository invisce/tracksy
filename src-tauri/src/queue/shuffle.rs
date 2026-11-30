use rand::Rng;

/// Performs Fisher-Yates shuffle on items, pinning the active item at index 0.
pub fn fisher_yates_pin_active<T: Clone + PartialEq, R: Rng>(
    items: &[T],
    active_idx: usize,
    rng: &mut R,
) -> Vec<T> {
    if items.is_empty() {
        return Vec::new();
    }
    if items.len() == 1 {
        return items.to_vec();
    }

    let active_item = if active_idx < items.len() {
        items[active_idx].clone()
    } else {
        items[0].clone()
    };

    let mut rest: Vec<T> = items
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != active_idx)
        .map(|(_, item)| item.clone())
        .collect();

    let len = rest.len();
    if len > 1 {
        for i in (1..len).rev() {
            let j = rng.gen_range(0..=i);
            rest.swap(i, j);
        }
    }

    let mut result = Vec::with_capacity(items.len());
    result.push(active_item);
    result.extend(rest);
    result
}

/// Shuffles indices array pinning the active index to position 0.
pub fn shuffle_indices<R: Rng>(indices: &[usize], current_ptr: usize, rng: &mut R) -> Vec<usize> {
    if indices.is_empty() {
        return Vec::new();
    }
    if indices.len() == 1 {
        return indices.to_vec();
    }

    let active_val = if current_ptr < indices.len() {
        indices[current_ptr]
    } else {
        indices[0]
    };

    let mut rest: Vec<usize> = indices
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != current_ptr)
        .map(|(_, &val)| val)
        .collect();

    let len = rest.len();
    if len > 1 {
        for i in (1..len).rev() {
            let j = rng.gen_range(0..=i);
            rest.swap(i, j);
        }
    }

    let mut result = Vec::with_capacity(indices.len());
    result.push(active_val);
    result.extend(rest);
    result
}
