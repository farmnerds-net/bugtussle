//! Numeric parameters of a CSI or DCS sequence.

/// The most parameter values (parameters and subparameters together) one
/// sequence may carry. Values beyond this are dropped and the sequence is
/// flagged `ignore`.
pub const MAX_PARAMS: usize = 32;

/// The parameters of one control sequence.
///
/// A sequence such as `CSI 1 ; 38:2::255:0:0 m` carries two parameters. The
/// first is the single value `1`. The second is a group of subparameters
/// separated by colons: `38, 2, 0, 255, 0, 0`. Iterating yields one slice per
/// parameter, so that sequence yields `[1]` then `[38, 2, 0, 255, 0, 0]`.
///
/// An omitted value is stored as `0`, which every sequence that takes a
/// default treats as "use the default". The few sequences where an omitted
/// value and a zero mean different things ask [`Params::is_given`]. Each
/// value saturates at `u16::MAX`, so a hostile `CSI 99999999 @` can never
/// ask for more than 65,535 of anything.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Params {
    values: [u16; MAX_PARAMS],
    /// `true` when the value at the same index continues the previous
    /// parameter as a subparameter.
    continues: [bool; MAX_PARAMS],
    /// Bit `n` is set when the value at index `n` was written with at least
    /// one digit, and clear when it was left out.
    given: u32,
    len: usize,
}

impl Params {
    /// An empty parameter list.
    pub const fn new() -> Self {
        Self {
            values: [0; MAX_PARAMS],
            continues: [false; MAX_PARAMS],
            given: 0,
            len: 0,
        }
    }

    /// Remove every parameter.
    pub(crate) fn clear(&mut self) {
        self.len = 0;
        self.given = 0;
    }

    /// Append a value. `subparameter` says whether it continues the previous
    /// parameter, `given` whether it was written out or left empty. Returns
    /// `false`, storing nothing, when the list is full.
    pub(crate) fn push(&mut self, value: u16, subparameter: bool, given: bool) -> bool {
        if self.len == MAX_PARAMS {
            return false;
        }
        self.values[self.len] = value;
        self.given |= u32::from(given) << self.len;
        self.continues[self.len] = subparameter && self.len > 0;
        self.len += 1;
        true
    }

    /// The number of parameters. A group of subparameters counts once.
    pub fn len(&self) -> usize {
        self.continues[..self.len].iter().filter(|c| !**c).count()
    }

    /// Whether the sequence carried no parameters at all.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Every value in order, with subparameter grouping flattened away.
    pub fn flat(&self) -> &[u16] {
        &self.values[..self.len]
    }

    /// Iterate over the parameters. Each item is the parameter's value
    /// followed by its subparameters, if it has any.
    pub fn iter(&self) -> ParamsIter<'_> {
        ParamsIter {
            params: self,
            index: 0,
        }
    }

    /// The first value of parameter `index`, or `default` when the parameter
    /// is absent or zero. This is the lookup almost every sequence wants:
    /// `CSI A`, `CSI 0 A` and `CSI 1 A` all move the cursor up one line.
    pub fn get_or(&self, index: usize, default: u16) -> u16 {
        match self.iter().nth(index).and_then(|group| group.first()) {
            Some(&value) if value != 0 => value,
            _ => default,
        }
    }

    /// Whether parameter `index` was written out, as opposed to left empty
    /// or missing. `CSI 8 ; ; 100 t` gives its second parameter no value,
    /// which xterm reads as "keep the current height", while `CSI 8 ; 0 ;
    /// 100 t` gives it a zero, which means "as tall as the screen".
    pub fn is_given(&self, index: usize) -> bool {
        let start = (0..self.len).filter(|&at| !self.continues[at]).nth(index);
        start.is_some_and(|at| self.given & (1 << at) != 0)
    }
}

impl Default for Params {
    fn default() -> Self {
        Self::new()
    }
}

impl core::fmt::Debug for Params {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<'a> IntoIterator for &'a Params {
    type Item = &'a [u16];
    type IntoIter = ParamsIter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Iterator over the parameters of a sequence. See [`Params::iter`].
#[derive(Debug, Clone)]
pub struct ParamsIter<'a> {
    params: &'a Params,
    index: usize,
}

impl<'a> Iterator for ParamsIter<'a> {
    type Item = &'a [u16];

    fn next(&mut self) -> Option<Self::Item> {
        let start = self.index;
        if start >= self.params.len {
            return None;
        }
        let mut end = start + 1;
        while end < self.params.len && self.params.continues[end] {
            end += 1;
        }
        self.index = end;
        Some(&self.params.values[start..end])
    }
}
