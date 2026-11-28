/// Timer 0 in the firmware's internal-clock, free-running mode.
#[derive(Debug, Clone, Default)]
pub(crate) struct Timer {
    pub tstr: u8,
    pub tcr: u8,
    pub tier: u8,
    pub status: u8,
    pub count: u16,
    pub pending: bool,
    last: u64,
}

impl Timer {
    pub fn advance(&mut self, cycle: u64) {
        let previous = self.last;
        self.last = cycle;
        if self.tstr & 1 == 0 || self.tcr & 4 != 0 {
            return;
        }
        let shift = self.tcr & 3;
        let phase = match (shift, self.tcr & 0x18) {
            (2.., 0x08) => 1 << (shift - 1),
            _ => 0,
        };
        let shift = shift - u8::from(shift >= 2 && self.tcr & 0x10 != 0);
        let ticks = ((cycle + phase) >> shift) - ((previous + phase) >> shift);
        let next = u64::from(self.count) + ticks;
        if next >= 0x10000 {
            // Both compare registers retain their reset value of ffff.
            self.status |= 7;
            self.pending |= self.tier & 4 != 0;
        }
        self.count = next as u16;
    }
}
