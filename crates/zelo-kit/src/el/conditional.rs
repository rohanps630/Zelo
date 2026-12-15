//! Conditional element builders: apply a builder closure only when a
//! condition holds, so a view plan stays one expression instead of a
//! block of `let mut el = ..; if .. { el = el.bg(..) }`.

use super::El;

impl El {
    /// Applies `f` to this element when `cond` is true, otherwise returns it
    /// unchanged.
    ///
    /// Chaining keeps every earlier builder call, because `f` receives the
    /// element as built so far.
    ///
    /// ```
    /// # use zelo_kit::El;
    /// let el = El::col().when(true, |el| el.gap(4.0));
    /// ```
    #[must_use]
    pub fn when(self, cond: bool, f: impl FnOnce(El) -> El) -> El {
        if cond { f(self) } else { self }
    }

    /// Applies `f` to this element and the inner value when `opt` is `Some`,
    /// otherwise returns the element unchanged.
    ///
    /// This is the `Option` form of [`El::when`]: the closure gets the value,
    /// so there is no second `if let` in the view.
    ///
    /// ```
    /// # use zelo_kit::El;
    /// let label: Option<&str> = Some("Zelo");
    /// let el = El::col().when_some(label, |el, name| el.child(El::text(name)));
    /// ```
    #[must_use]
    pub fn when_some<T>(self, opt: Option<T>, f: impl FnOnce(El, T) -> El) -> El {
        match opt {
            Some(value) => f(self, value),
            None => self,
        }
    }
}
