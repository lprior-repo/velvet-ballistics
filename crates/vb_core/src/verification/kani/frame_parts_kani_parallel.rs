mod parallel_in_flight_kani {
    use crate::frame::{RunFrame, StepIdx};
    use crate::ids::RunId;

    #[kani::proof]
    // Eager comparison of the 27-byte overflow label plus loop exit.
    #[kani::unwind(28)]
    fn add_parallel_in_flight_no_panic() {
        let count: u16 = kani::any();

        let Ok(mut frame) = RunFrame::new(RunId::new(0), StepIdx::ZERO, 2, 4) else {
            panic!("valid dimensions rejected")
        };

        kani::cover(count == u16::MAX, "max count");
        kani::cover(count == 0, "zero count");
        kani::cover(count > 0 && count < u16::MAX, "normal count");

        let result = frame.add_parallel_in_flight(count);
        assert_eq!(frame.parallel_in_flight(), count);
        kani::assert(result.is_ok(), "add_parallel_in_flight must not panic");
    }

    #[kani::proof]
    // Eager comparison of the 28-byte underflow label plus loop exit.
    #[kani::unwind(29)]
    fn sub_parallel_in_flight_no_panic() {
        let count: u16 = kani::any();

        let Ok(mut frame) = RunFrame::new(RunId::new(0), StepIdx::ZERO, 2, 4) else {
            panic!("valid dimensions rejected")
        };

        let result = frame.sub_parallel_in_flight(count);
        assert_eq!(result.is_ok(), count == 0);
        assert_eq!(frame.parallel_in_flight(), 0);
    }
}
