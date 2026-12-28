use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::workflow::{
    ErrorRouting, ExtraFields, Nullability, Presence, SecretResultPolicy, Secretness,
};

// Compare against primitive wire types, including the unconsumed suffix. A
// slot without a handler is accepted but dropped by the legacy decoder.
pub(crate) fn check(bytes: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    macro_rules! flag {
        ($ty:ident, $off:ident, $on:ident) => {
            check_assert_eq!(
                postcard::take_from_bytes::<$ty>(bytes),
                postcard::take_from_bytes::<bool>(bytes)
                    .map(|(v, rest)| (if v { $ty::$on } else { $ty::$off }, rest))
            );
            check_assert_eq!(postcard::to_allocvec(&$ty::$off), Ok(vec![0]));
            check_assert_eq!(postcard::to_allocvec(&$ty::$on), Ok(vec![1]));
        };
    }
    flag!(Presence, Required, Optional);
    flag!(Nullability, NonNullable, Nullable);
    flag!(SecretResultPolicy, Deny, Allow);
    flag!(Secretness, NonSecret, Secret);
    check_assert_eq!(
        postcard::take_from_bytes::<ExtraFields>(bytes),
        postcard::take_from_bytes::<Option<bool>>(bytes).map(|(v, rest)| {
            let policy = match v {
                None => ExtraFields::Unspecified,
                Some(false) => ExtraFields::Reject,
                Some(true) => ExtraFields::Allow,
            };
            (policy, rest)
        })
    );
    for (policy, wire) in [
        (ExtraFields::Unspecified, vec![0]),
        (ExtraFields::Reject, vec![1, 0]),
        (ExtraFields::Allow, vec![1, 1]),
    ] {
        check_assert_eq!(postcard::to_allocvec(&policy), Ok(wire));
    }
    let actual = postcard::take_from_bytes::<ErrorRouting>(bytes);
    let expected = postcard::take_from_bytes::<(Option<u16>, Option<u16>)>(bytes).map(
        |((handler, slot), rest)| {
            let route = handler.map_or(ErrorRouting::None, |id| ErrorRouting::Handler {
                handler: StepIdx::new(id),
                error_slot: slot.map(SlotIdx::new),
            });
            (route, rest)
        },
    );
    check_assert_eq!(actual, expected);
    if let Ok((route, _)) = actual {
        let canonical = match route {
            ErrorRouting::None => (None, None),
            ErrorRouting::Handler {
                handler,
                error_slot,
            } => (Some(handler.get()), error_slot.map(SlotIdx::get)),
        };
        check_assert_eq!(
            postcard::to_allocvec(&route)?,
            postcard::to_allocvec(&canonical)?
        );
    }
    Ok(())
}
