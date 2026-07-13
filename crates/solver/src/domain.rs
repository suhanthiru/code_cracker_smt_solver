//! Digit domains: each of the 6 code positions holds a set of still-possible
//! digits 0-9, stored as a 10-bit mask. This is the state the solver reasons
//! over and the state the digit-grid visualization renders.

/// Bitmask over digits 0..=9. Bit d set = digit d still possible.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Domain(pub u16);

pub const ALL_DIGITS: u16 = 0x3FF;
/// Bits of the even digits 0,2,4,6,8.
pub const EVEN_MASK: u16 = 0b01_0101_0101;
/// Bits of the odd digits 1,3,5,7,9.
pub const ODD_MASK: u16 = 0b10_1010_1010;

impl Domain {
    pub const FULL: Domain = Domain(ALL_DIGITS);

    pub fn from_digit(d: u8) -> Self {
        Domain(1 << d)
    }

    pub fn contains(self, d: u8) -> bool {
        (self.0 >> d) & 1 == 1
    }

    pub fn remove(&mut self, d: u8) {
        self.0 &= !(1u16 << d);
    }

    pub fn count(self) -> u32 {
        self.0.count_ones()
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The digit if exactly one remains.
    pub fn single(self) -> Option<u8> {
        if self.count() == 1 {
            Some(self.0.trailing_zeros() as u8)
        } else {
            None
        }
    }

    pub fn min(self) -> Option<u8> {
        if self.is_empty() {
            None
        } else {
            Some(self.0.trailing_zeros() as u8)
        }
    }

    pub fn max(self) -> Option<u8> {
        if self.is_empty() {
            None
        } else {
            Some(15 - self.0.leading_zeros() as u8)
        }
    }

    pub fn iter(self) -> impl Iterator<Item = u8> {
        (0..10u8).filter(move |d| self.contains(*d))
    }
}

/// One domain per code position.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Domains(pub [Domain; 6]);

impl Domains {
    pub fn full() -> Self {
        Domains([Domain::FULL; 6])
    }

    pub fn assign(&mut self, pos: usize, d: u8) {
        self.0[pos] = Domain::from_digit(d);
    }

    /// The complete code if every position is down to a single digit.
    pub fn all_assigned(&self) -> Option<[u8; 6]> {
        let mut code = [0u8; 6];
        for (i, dom) in self.0.iter().enumerate() {
            code[i] = dom.single()?;
        }
        Some(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_domain_has_all_ten() {
        let d = Domain::FULL;
        assert_eq!(d.count(), 10);
        assert_eq!(d.min(), Some(0));
        assert_eq!(d.max(), Some(9));
        assert!((0..10).all(|x| d.contains(x)));
    }

    #[test]
    fn remove_and_single() {
        let mut d = Domain::FULL;
        for x in 0..9 {
            d.remove(x);
        }
        assert_eq!(d.single(), Some(9));
        d.remove(9);
        assert!(d.is_empty());
        assert_eq!(d.single(), None);
    }

    #[test]
    fn parity_masks_partition() {
        assert_eq!(EVEN_MASK | ODD_MASK, ALL_DIGITS);
        assert_eq!(EVEN_MASK & ODD_MASK, 0);
    }

    #[test]
    fn all_assigned() {
        let mut doms = Domains::full();
        assert_eq!(doms.all_assigned(), None);
        for (i, d) in [4u8, 0, 2, 1, 1, 3].iter().enumerate() {
            doms.assign(i, *d);
        }
        assert_eq!(doms.all_assigned(), Some([4, 0, 2, 1, 1, 3]));
    }
}
