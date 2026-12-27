#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::frame::RunFrame;
use crate::ids::{RunId, StepIdx};

// Neither counter update reads slots. One slot exercises the real constructor.
fn make_test_frame(max_pif: u16) -> Result<RunFrame, crate::errors::CoreError> {
    RunFrame::new(RunId::new(0), StepIdx::new(0), 1, 1).map(|mut frame: RunFrame| {
        frame.set_max_parallel_in_flight(max_pif);
        frame
    })
}

#[kani::proof]
// The longest eager invariant label is 28 bytes plus loop exit.
// This also covers the ten-operation trace and one-slot initialization.
#[kani::unwind(29)]
fn kani_parallel_in_flight_lifecycle() {
    let max_pif: u16 = kani::any();

    let mut frame = match make_test_frame(max_pif) {
        Ok(f) => f,
        Err(_) => panic!("valid frame dimensions rejected"),
    };

    assert_eq!(frame.parallel_in_flight(), 0, "PIF must start at 0");
    assert_eq!(
        frame.max_parallel_in_flight(),
        max_pif,
        "max_PIF must match configured limit"
    );

    kani::cover!(frame.parallel_in_flight() == 0);
    kani::cover!(frame.max_parallel_in_flight() == max_pif);

    // Preserve every trace length from zero through ten.
    let ops_count = kani::any::<u8>() % 11;

    for _ in 0..ops_count {
        let op: u8 = kani::any();
        let count: u16 = kani::any();

        match op % 2 {
            0 => match frame.add_parallel_in_flight(count) {
                Ok(()) => {
                    let pif = frame.parallel_in_flight();
                    assert!(
                        pif <= max_pif,
                        "PIF {} must not exceed max {}",
                        pif,
                        max_pif
                    );
                    assert!(
                        frame.max_parallel_in_flight() >= pif,
                        "tracked max {} must be >= current PIF {}",
                        frame.max_parallel_in_flight(),
                        pif
                    );
                }
                Err(_) => {
                    let pif = frame.parallel_in_flight();
                    assert!(pif <= max_pif, "PIF must remain ≤ max after failed add");
                }
            },
            _ => match frame.sub_parallel_in_flight(count) {
                Ok(()) => {
                    let pif = frame.parallel_in_flight();
                    assert!(pif <= max_pif, "PIF {} must be ≤ max {}", pif, max_pif);
                }
                Err(_) => {}
            },
        }

        let pif = frame.parallel_in_flight();
        assert!(
            pif <= max_pif,
            "PIF invariant: {} must be ≤ max_PIF {}",
            pif,
            max_pif
        );
    }

    kani::cover!(frame.parallel_in_flight() > 0);
    kani::cover!(frame.max_parallel_in_flight() > 0);
    kani::cover!(frame.parallel_in_flight() == frame.max_parallel_in_flight());
}

#[kani::proof]
// The overflow label comparison reads 27 bytes plus loop exit.
#[kani::unwind(28)]
fn kani_parallel_in_flight_overflow_rejection() {
    let mut frame = match make_test_frame(u16::MAX) {
        Ok(f) => f,
        Err(_) => panic!("valid frame dimensions rejected"),
    };

    frame.set_max_parallel_in_flight(u16::MAX);
    assert!(frame.add_parallel_in_flight(u16::MAX - 10).is_ok());
    let pif_before = frame.parallel_in_flight();

    let result = frame.add_parallel_in_flight(20);
    match result {
        Ok(()) => {
            let pif = frame.parallel_in_flight();
            assert!(pif >= pif_before);
        }
        Err(_) => {
            assert_eq!(
                frame.parallel_in_flight(),
                pif_before,
                "PIF must be unchanged after overflow rejection"
            );
        }
    }

    assert!(result.is_err(), "overflow must be rejected");
    kani::cover!(result.is_err());
}

#[kani::proof]
// The underflow label comparison reads 28 bytes plus loop exit.
#[kani::unwind(29)]
fn kani_parallel_in_flight_underflow_rejection() {
    let mut frame = match make_test_frame(256) {
        Ok(f) => f,
        Err(_) => panic!("valid frame dimensions rejected"),
    };

    let result = frame.sub_parallel_in_flight(1);
    assert!(
        result.is_err(),
        "sub_parallel_in_flight(1) from PIF=0 must return error"
    );
    assert_eq!(
        frame.parallel_in_flight(),
        0,
        "PIF must remain 0 after underflow rejection"
    );

    kani::cover!(result.is_err());
}
