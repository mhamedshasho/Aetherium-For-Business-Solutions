//! Deterministic inventory cost consumption primitives.
//!
//! This module operates on trusted, persisted cost layers supplied in receipt
//! order. It does not persist movements or choose a tenant's costing policy.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostLayer {
    pub layer_id: String,
    pub quantity: u64,
    pub remaining_cost_minor: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostingMethod {
    Fifo,
    WeightedAverage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CostingError {
    InvalidLayer { index: usize },
    DuplicateLayerId,
    ZeroIssueQuantity,
    InsufficientQuantity { available: u64, requested: u64 },
    ArithmeticOverflow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostConsumption {
    pub issued_quantity: u64,
    pub issued_cost_minor: u64,
    pub remaining_layers: Vec<CostLayer>,
}

/// Consumes quantity from cost layers using FIFO or a moving weighted-average
/// calculation. The returned cost and remaining layer values conserve the
/// exact input value; no floating-point arithmetic or silent value loss occurs.
pub fn consume_cost(
    layers: &[CostLayer],
    quantity: u64,
    method: CostingMethod,
) -> Result<CostConsumption, CostingError> {
    if quantity == 0 {
        return Err(CostingError::ZeroIssueQuantity);
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut available = 0_u64;
    let mut total_cost = 0_u64;
    for (index, layer) in layers.iter().enumerate() {
        if layer.layer_id.trim().is_empty() || layer.quantity == 0 {
            return Err(CostingError::InvalidLayer { index });
        }
        if !seen.insert(layer.layer_id.as_str()) {
            return Err(CostingError::DuplicateLayerId);
        }
        available = available.checked_add(layer.quantity).ok_or(CostingError::ArithmeticOverflow)?;
        total_cost = total_cost.checked_add(layer.remaining_cost_minor).ok_or(CostingError::ArithmeticOverflow)?;
    }
    if quantity > available {
        return Err(CostingError::InsufficientQuantity { available, requested: quantity });
    }

    match method {
        CostingMethod::Fifo => {
            let mut remaining = quantity;
            let mut issued_cost = 0_u64;
            let mut updated = Vec::with_capacity(layers.len());
            for layer in layers {
                if remaining == 0 {
                    updated.push(layer.clone());
                    continue;
                }
                let take = remaining.min(layer.quantity);
                let layer_cost = if take == layer.quantity {
                    layer.remaining_cost_minor
                } else {
                    ((layer.remaining_cost_minor as u128) * (take as u128)
                        / (layer.quantity as u128)) as u64
                };
                issued_cost = issued_cost.checked_add(layer_cost).ok_or(CostingError::ArithmeticOverflow)?;
                remaining -= take;
                let left_qty = layer.quantity - take;
                let left_cost = layer.remaining_cost_minor - layer_cost;
                if left_qty > 0 {
                    updated.push(CostLayer {
                        layer_id: layer.layer_id.clone(),
                        quantity: left_qty,
                        remaining_cost_minor: left_cost,
                    });
                }
            }
            Ok(CostConsumption { issued_quantity: quantity, issued_cost_minor: issued_cost, remaining_layers: updated })
        }
        CostingMethod::WeightedAverage => {
            let issued_cost = if quantity == available {
                total_cost
            } else {
                ((total_cost as u128) * (quantity as u128) / (available as u128)) as u64
            };
            let remaining_quantity = available - quantity;
            let remaining_cost = total_cost - issued_cost;
            let remaining_layers = if remaining_quantity == 0 {
                Vec::new()
            } else {
                vec![CostLayer {
                    layer_id: "weighted-average-balance".to_owned(),
                    quantity: remaining_quantity,
                    remaining_cost_minor: remaining_cost,
                }]
            };
            Ok(CostConsumption { issued_quantity: quantity, issued_cost_minor: issued_cost, remaining_layers })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layers() -> Vec<CostLayer> {
        vec![
            CostLayer { layer_id: "p1".into(), quantity: 2, remaining_cost_minor: 1_000 },
            CostLayer { layer_id: "p2".into(), quantity: 3, remaining_cost_minor: 1_800 },
        ]
    }

    #[test]
    fn fifo_consumes_oldest_layer_first_and_conserves_value() {
        let result = consume_cost(&layers(), 3, CostingMethod::Fifo).unwrap();
        assert_eq!(result.issued_cost_minor, 1_600);
        assert_eq!(result.remaining_layers, vec![
            CostLayer { layer_id: "p2".into(), quantity: 2, remaining_cost_minor: 1_200 },
        ]);
    }

    #[test]
    fn weighted_average_conserves_total_cost_after_partial_issue() {
        let result = consume_cost(&layers(), 2, CostingMethod::WeightedAverage).unwrap();
        assert_eq!(result.issued_cost_minor, 1_120);
        assert_eq!(result.remaining_layers[0].quantity, 3);
        assert_eq!(result.remaining_layers[0].remaining_cost_minor, 1_680);
        assert_eq!(result.issued_cost_minor + result.remaining_layers[0].remaining_cost_minor, 2_800);
    }

    #[test]
    fn full_depletion_issues_exact_remaining_cost() {
        let result = consume_cost(&layers(), 5, CostingMethod::WeightedAverage).unwrap();
        assert_eq!(result.issued_cost_minor, 2_800);
        assert!(result.remaining_layers.is_empty());
    }

    #[test]
    fn rejects_insufficient_quantity_and_zero_issue() {
        assert_eq!(consume_cost(&layers(), 6, CostingMethod::Fifo),
            Err(CostingError::InsufficientQuantity { available: 5, requested: 6 }));
        assert_eq!(consume_cost(&layers(), 0, CostingMethod::Fifo), Err(CostingError::ZeroIssueQuantity));
    }

    #[test]
    fn rejects_duplicate_layer_ids() {
        let duplicate = vec![layers()[0].clone(), layers()[0].clone()];
        assert_eq!(consume_cost(&duplicate, 1, CostingMethod::Fifo), Err(CostingError::DuplicateLayerId));
    }
}
