use std::num::NonZeroU64;

pub struct Random(u64);

impl Random {
    pub fn new(seed: NonZeroU64) -> Random {
        Random(seed.get())
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub fn below(&mut self, bound: usize) -> usize {
        let bound = u64::try_from(bound).expect("a bound fits in u64");
        let bound = NonZeroU64::new(bound).expect("a bound that is not zero");
        usize::try_from(self.next() % bound).expect("below a usize bound")
    }
}
