//! Exact, deterministic restoration of original sale cost on customer returns.
//!
//! A return restores the cost of the original sale allocations, never a newly
//! estimated unit cost. Callers must load source allocations and prior posted
//! restorations from one authorized, transactionally consistent snapshot.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalCostAllocation {
    pub original_line_id: String,
    pub allocation_number: u32,
    pub cost_layer_id: String,
    pub issued_quantity: u64,
    pub issued_cost_minor: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriorCostRestoration {
    pub original_line_id: String,
    pub allocation_number: u32,
    /// Cumulative quantity already restored from this original allocation.
    pub restored_quantity: u64,
    /// Cumulative cost already restored from this original allocation.
    pub restored_cost_minor: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReturnLineQuantity {
    pub original_line_id: String,
    pub quantity: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostRestoration {
    pub original_line_id: String,
    pub allocation_number: u32,
    pub cost_layer_id: String,
    pub quantity: u64,
    pub restored_cost_minor: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReturnCostingError {
    InvalidSource { index: usize },
    DuplicateSourceAllocation,
    InvalidPriorRestoration { index: usize },
    DuplicatePriorRestoration,
    UnknownOriginalLine,
    ZeroReturnQuantity,
    OverReturn { available: u64, requested: u64 },
    ArithmeticOverflow,
}

/// Allocates returned quantities across the original sale's cost allocations
/// in allocation-number order. Each allocation uses cumulative proportional
/// apportionment, with the final/full restoration receiving the exact remainder.
/// Splitting one return into multiple returns therefore cannot lose minor units.
pub fn allocate_return_cost(
    sources: &[OriginalCostAllocation],
    prior: &[PriorCostRestoration],
    returns: &[ReturnLineQuantity],
) -> Result<Vec<CostRestoration>, ReturnCostingError> {
    use std::collections::{BTreeMap, BTreeSet};

    let mut source_map: BTreeMap<(&str, u32), &OriginalCostAllocation> = BTreeMap::new();
    for (index, source) in sources.iter().enumerate() {
        if source.original_line_id.trim().is_empty()
            || source.cost_layer_id.trim().is_empty()
            || source.allocation_number == 0
            || source.issued_quantity == 0
        {
            return Err(ReturnCostingError::InvalidSource { index });
        }
        if source_map.insert((&source.original_line_id, source.allocation_number), source).is_some() {
            return Err(ReturnCostingError::DuplicateSourceAllocation);
        }
    }

    let mut prior_map: BTreeMap<(&str, u32), (u64, u64)> = BTreeMap::new();
    for (index, item) in prior.iter().enumerate() {
        if item.original_line_id.trim().is_empty()
            || item.allocation_number == 0
            || item.restored_quantity == 0
        {
            return Err(ReturnCostingError::InvalidPriorRestoration { index });
        }
        let key = (item.original_line_id.as_str(), item.allocation_number);
        if prior_map.insert(key, (item.restored_quantity, item.restored_cost_minor)).is_some() {
            return Err(ReturnCostingError::DuplicatePriorRestoration);
        }
    }

    for (key, (quantity, cost)) in &prior_map {
        let source = source_map.get(key).ok_or(ReturnCostingError::InvalidPriorRestoration { index: 0 })?;
        if *quantity > source.issued_quantity
            || *cost != apportioned_cost(source.issued_cost_minor, source.issued_quantity, *quantity)?
        {
            return Err(ReturnCostingError::InvalidPriorRestoration { index: 0 });
        }
    }

    // Previous returns must have consumed each line's allocation prefix. This
    // prevents a caller from restoring a later layer while an earlier one is
    // still outstanding, which would make subsequent partial returns unstable.
    let mut by_line: BTreeMap<&str, Vec<&OriginalCostAllocation>> = BTreeMap::new();
    for source in sources {
        by_line.entry(&source.original_line_id).or_default().push(source);
    }
    for line_sources in by_line.values_mut() {
        line_sources.sort_by_key(|source| source.allocation_number);
        let mut encountered_partial_or_empty = false;
        for source in line_sources.iter() {
            let restored = prior_map
                .get(&(source.original_line_id.as_str(), source.allocation_number))
                .map(|value| value.0)
                .unwrap_or(0);
            if encountered_partial_or_empty && restored > 0 {
                return Err(ReturnCostingError::InvalidPriorRestoration { index: 0 });
            }
            if restored < source.issued_quantity {
                encountered_partial_or_empty = true;
            }
        }
    }

    let mut requested_by_line: BTreeMap<&str, u64> = BTreeMap::new();
    for request in returns {
        if request.original_line_id.trim().is_empty() {
            return Err(ReturnCostingError::UnknownOriginalLine);
        }
        if request.quantity == 0 {
            return Err(ReturnCostingError::ZeroReturnQuantity);
        }
        let total = requested_by_line.entry(&request.original_line_id)
            .or_insert(0);
        *total = total.checked_add(request.quantity).ok_or(ReturnCostingError::ArithmeticOverflow)?;
    }

    let mut output = Vec::new();
    for (line_id, requested) in requested_by_line {
        let mut line_sources: Vec<&OriginalCostAllocation> = sources.iter()
            .filter(|s| s.original_line_id == line_id)
            .collect();
        line_sources.sort_by_key(|s| s.allocation_number);
        if line_sources.is_empty() {
            return Err(ReturnCostingError::UnknownOriginalLine);
        }
        let mut available = 0_u64;
        for source in &line_sources {
            let already = prior_map.get(&(line_id, source.allocation_number))
                .map(|v| v.0).unwrap_or(0);
            available = available.checked_add(source.issued_quantity - already)
                .ok_or(ReturnCostingError::ArithmeticOverflow)?;
        }
        if requested > available {
            return Err(ReturnCostingError::OverReturn { available, requested });
        }

        let mut remaining = requested;
        for source in line_sources {
            if remaining == 0 { break; }
            let key = (line_id, source.allocation_number);
            let (prior_qty, prior_cost) = prior_map.get(&key).copied().unwrap_or((0, 0));
            let take = remaining.min(source.issued_quantity - prior_qty);
            let cumulative_qty = prior_qty.checked_add(take)
                .ok_or(ReturnCostingError::ArithmeticOverflow)?;
            let cumulative_cost = apportioned_cost(
                source.issued_cost_minor, source.issued_quantity, cumulative_qty
            )?;
            let delta_cost = cumulative_cost.checked_sub(prior_cost)
                .ok_or(ReturnCostingError::ArithmeticOverflow)?;
            output.push(CostRestoration {
                original_line_id: source.original_line_id.clone(),
                allocation_number: source.allocation_number,
                cost_layer_id: source.cost_layer_id.clone(),
                quantity: take,
                restored_cost_minor: delta_cost,
            });
            remaining -= take;
        }
    }

    // A prior row for an unrelated source is rejected above; this also rejects
    // a request line that only exists in prior rows but not in source rows.
    Ok(output)
}

fn apportioned_cost(total_cost: u64, total_quantity: u64, cumulative_quantity: u64)
    -> Result<u64, ReturnCostingError>
{
    if total_quantity == 0 || cumulative_quantity > total_quantity {
        return Err(ReturnCostingError::ArithmeticOverflow);
    }
    if cumulative_quantity == total_quantity {
        return Ok(total_cost);
    }
    let value = (total_cost as u128)
        .checked_mul(cumulative_quantity as u128)
        .ok_or(ReturnCostingError::ArithmeticOverflow)?
        / total_quantity as u128;
    u64::try_from(value).map_err(|_| ReturnCostingError::ArithmeticOverflow)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources() -> Vec<OriginalCostAllocation> {
        vec![
            OriginalCostAllocation { original_line_id: "line-a".into(), allocation_number: 1,
                cost_layer_id: "layer-old".into(), issued_quantity: 2, issued_cost_minor: 101 },
            OriginalCostAllocation { original_line_id: "line-a".into(), allocation_number: 2,
                cost_layer_id: "layer-new".into(), issued_quantity: 3, issued_cost_minor: 200 },
        ]
    }

    #[test]
    fn full_return_restores_exact_original_cost_by_layer() {
        let result = allocate_return_cost(&sources(), &[], &[ReturnLineQuantity {
            original_line_id: "line-a".into(), quantity: 5,
        }]).unwrap();
        assert_eq!(result.iter().map(|r| r.restored_cost_minor).sum::<u64>(), 301);
        assert_eq!(result.iter().map(|r| r.quantity).sum::<u64>(), 5);
        assert_eq!(result[0].cost_layer_id, "layer-old");
        assert_eq!(result[0].restored_cost_minor, 101);
        assert_eq!(result[1].restored_cost_minor, 200);
    }

    #[test]
    fn split_returns_preserve_every_minor_unit() {
        let first = allocate_return_cost(&sources(), &[], &[ReturnLineQuantity {
            original_line_id: "line-a".into(), quantity: 1,
        }]).unwrap();
        let prior = vec![PriorCostRestoration {
            original_line_id: "line-a".into(), allocation_number: 1,
            restored_quantity: 1, restored_cost_minor: first[0].restored_cost_minor,
        }];
        let second = allocate_return_cost(&sources(), &prior, &[ReturnLineQuantity {
            original_line_id: "line-a".into(), quantity: 4,
        }]).unwrap();
        let total = first.iter().chain(second.iter())
            .map(|r| r.restored_cost_minor).sum::<u64>();
        assert_eq!(total, 301);
    }

    #[test]
    fn rejects_over_return() {
        assert_eq!(
            allocate_return_cost(&sources(), &[], &[ReturnLineQuantity {
                original_line_id: "line-a".into(), quantity: 6,
            }]),
            Err(ReturnCostingError::OverReturn { available: 5, requested: 6 })
        );
    }

    #[test]
    fn rejects_duplicate_source_allocation() {
        let mut duplicate = sources();
        duplicate.push(duplicate[0].clone());
        assert_eq!(
            allocate_return_cost(&duplicate, &[], &[]),
            Err(ReturnCostingError::DuplicateSourceAllocation)
        );
    }

    #[test]
    fn rejects_inconsistent_prior_restoration() {
        let prior = vec![PriorCostRestoration {
            original_line_id: "line-a".into(), allocation_number: 1,
            restored_quantity: 1, restored_cost_minor: 99,
        }];
        assert_eq!(
            allocate_return_cost(&sources(), &prior, &[]),
            Err(ReturnCostingError::InvalidPriorRestoration { index: 0 })
        );
    }

    #[test]
    fn rejects_non_prefix_prior_restoration() {
        let prior = vec![PriorCostRestoration {
            original_line_id: "line-a".into(), allocation_number: 2,
            restored_quantity: 1, restored_cost_minor: 66,
        }];
        assert_eq!(
            allocate_return_cost(&sources(), &prior, &[]),
            Err(ReturnCostingError::InvalidPriorRestoration { index: 0 })
        );
    }

    #[test]
    fn full_final_slice_receives_rounding_remainder() {
        let source = vec![OriginalCostAllocation {
            original_line_id: "x".into(), allocation_number: 1,
            cost_layer_id: "l".into(), issued_quantity: 3, issued_cost_minor: 2,
        }];
        let prior = vec![PriorCostRestoration {
            original_line_id: "x".into(), allocation_number: 1,
            restored_quantity: 2, restored_cost_minor: 1,
        }];
        let result = allocate_return_cost(&source, &prior, &[ReturnLineQuantity {
            original_line_id: "x".into(), quantity: 1,
        }]).unwrap();
        assert_eq!(result[0].restored_cost_minor, 1);
    }
}
