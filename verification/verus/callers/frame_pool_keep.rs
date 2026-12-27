const CALLS: [&str; 2] = ["frame_pool::on_release", "super::on_release"];

#[path = "crates/vb_runtime/src/frame_pool/shapes.rs"]
mod shapes {
impl FramePools {
    pub(crate) fn release(&mut self, frame: RunFrame) {
        let shape = (frame.step_count(), frame.slot_count());
        for _ in 0..=self.pools.len() {
            match self.decide(shape) {
                Some(Keep::Store) => {
                    if let Some(pool) = self.pools.get_mut(&shape) {
                        pool.release(frame);
                    }
                    return;
                }
                Some(Keep::MakeRoom) if self.drop_oldest_other(shape) => {}
                Some(Keep::MakeRoom | Keep::Drop) => {
                    if let Some(pool) = self.pools.get_mut(&shape) {
                        pool.give_back();
                    }
                    return;
                }
                None => return,
            }
        }
    }

    fn decide(&self, shape: Shape) -> Option<Keep> {
        let idle = self.pools.get(&shape)?.idle();
        let frame = frame_bytes(shape.0, shape.1);
        Some(on_release(
            idle,
            MAX_IDLE_FRAMES,
            self.idle_bytes(),
            frame,
            MAX_IDLE_BYTES,
        ))
    }

}
}
