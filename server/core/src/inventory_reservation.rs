//! Stock reservation calculations and lifecycle validation.
//!
//! These rules are pure. Production adapters must lock the stock position and
//! reservation row, revalidate both, and persist each transition atomically.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockPosition {
    pub tenant_id: String,
    pub product_id: String,
    pub warehouse_id: String,
    pub on_hand: u64,
    pub reserved: u64,
}

impl StockPosition {
    pub fn available(&self) -> Result<u64, ReservationError> {
        self.on_hand.checked_sub(self.reserved).ok_or(ReservationError::ReservedExceedsOnHand)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReservationStatus {
    Active,
    Released,
    Consumed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reservation {
    pub tenant_id: String,
    pub reservation_id: String,
    pub product_id: String,
    pub warehouse_id: String,
    pub quantity: u64,
    pub status: ReservationStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReservationAction {
    Reserve,
    Release,
    Consume,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReservationPlan {
    pub action: ReservationAction,
    pub reservation: Reservation,
    /// Signed change to the position's reserved quantity.
    pub reserved_delta: i128,
    /// Signed change to physical on-hand quantity.
    pub on_hand_delta: i128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReservationError {
    MissingIdentity,
    ZeroQuantity,
    ReservedExceedsOnHand,
    InsufficientAvailableStock,
    InvalidTransition,
    QuantityOverflow,
}

/// Creates a reservation proposal. The caller must persist the reservation
/// and reserved-quantity increase in one transaction after locking the row.
pub fn build_reservation(
    position: &StockPosition,
    reservation_id: &str,
    quantity: u64,
) -> Result<ReservationPlan, ReservationError> {
    if position.tenant_id.trim().is_empty()
        || position.product_id.trim().is_empty()
        || position.warehouse_id.trim().is_empty()
        || reservation_id.trim().is_empty()
    {
        return Err(ReservationError::MissingIdentity);
    }
    if quantity == 0 {
        return Err(ReservationError::ZeroQuantity);
    }
    if position.available()? < quantity {
        return Err(ReservationError::InsufficientAvailableStock);
    }
    Ok(ReservationPlan {
        action: ReservationAction::Reserve,
        reservation: Reservation {
            tenant_id: position.tenant_id.trim().to_owned(),
            reservation_id: reservation_id.trim().to_owned(),
            product_id: position.product_id.trim().to_owned(),
            warehouse_id: position.warehouse_id.trim().to_owned(),
            quantity,
            status: ReservationStatus::Active,
        },
        reserved_delta: i128::from(quantity),
        on_hand_delta: 0,
    })
}

/// Releases or consumes an active reservation. Consumption reduces both
/// on-hand and reserved quantities by the same amount.
pub fn transition_reservation(
    reservation: &Reservation,
    action: ReservationAction,
) -> Result<ReservationPlan, ReservationError> {
    if reservation.tenant_id.trim().is_empty()
        || reservation.reservation_id.trim().is_empty()
        || reservation.product_id.trim().is_empty()
        || reservation.warehouse_id.trim().is_empty()
    {
        return Err(ReservationError::MissingIdentity);
    }
    if reservation.quantity == 0 {
        return Err(ReservationError::ZeroQuantity);
    }
    if reservation.status != ReservationStatus::Active {
        return Err(ReservationError::InvalidTransition);
    }

    let (status, reserved_delta, on_hand_delta) = match action {
        ReservationAction::Release => (ReservationStatus::Released, -i128::from(reservation.quantity), 0),
        ReservationAction::Consume => (ReservationStatus::Consumed, -i128::from(reservation.quantity), -i128::from(reservation.quantity)),
        ReservationAction::Reserve => return Err(ReservationError::InvalidTransition),
    };
    let mut next = reservation.clone();
    next.status = status;
    Ok(ReservationPlan {
        action,
        reservation: next,
        reserved_delta,
        on_hand_delta,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn position() -> StockPosition {
        StockPosition {
            tenant_id: "tenant-1".into(),
            product_id: "SKU-1".into(),
            warehouse_id: "MAIN".into(),
            on_hand: 10,
            reserved: 3,
        }
    }

    fn active() -> Reservation {
        Reservation {
            tenant_id: "tenant-1".into(),
            reservation_id: "RSV-1".into(),
            product_id: "SKU-1".into(),
            warehouse_id: "MAIN".into(),
            quantity: 4,
            status: ReservationStatus::Active,
        }
    }

    #[test]
    fn reserves_only_free_stock() {
        let plan = build_reservation(&position(), "RSV-2", 7).unwrap();
        assert_eq!(plan.reserved_delta, 7);
        assert_eq!(plan.on_hand_delta, 0);
    }

    #[test]
    fn rejects_reservation_above_available_stock() {
        assert_eq!(build_reservation(&position(), "RSV-2", 8), Err(ReservationError::InsufficientAvailableStock));
    }

    #[test]
    fn rejects_zero_quantity() {
        assert_eq!(build_reservation(&position(), "RSV-2", 0), Err(ReservationError::ZeroQuantity));
    }

    #[test]
    fn rejects_corrupt_reserved_balance() {
        let mut value = position();
        value.reserved = 11;
        assert_eq!(value.available(), Err(ReservationError::ReservedExceedsOnHand));
    }

    #[test]
    fn release_frees_reserved_stock_without_changing_on_hand() {
        let plan = transition_reservation(&active(), ReservationAction::Release).unwrap();
        assert_eq!(plan.reservation.status, ReservationStatus::Released);
        assert_eq!(plan.reserved_delta, -4);
        assert_eq!(plan.on_hand_delta, 0);
    }

    #[test]
    fn consume_reduces_on_hand_and_reserved_by_same_quantity() {
        let plan = transition_reservation(&active(), ReservationAction::Consume).unwrap();
        assert_eq!(plan.reservation.status, ReservationStatus::Consumed);
        assert_eq!(plan.reserved_delta, -4);
        assert_eq!(plan.on_hand_delta, -4);
    }

    #[test]
    fn completed_reservation_cannot_be_released_or_consumed_again() {
        let released = transition_reservation(&active(), ReservationAction::Release).unwrap().reservation;
        assert_eq!(transition_reservation(&released, ReservationAction::Release), Err(ReservationError::InvalidTransition));
    }
}
