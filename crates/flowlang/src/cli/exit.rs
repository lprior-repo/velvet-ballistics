//! Process exit statuses assigned by "The compiler".

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Exit {
    Accepted,
    Refused,
    Usage,
    Input,
    NoVerdict,
}

impl Exit {
    pub(crate) const fn code(self) -> u8 {
        match self {
            Self::Accepted => 0,
            Self::Refused => 1,
            Self::Usage => 2,
            Self::Input => 3,
            Self::NoVerdict => 4,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Exit;

    #[test]
    fn every_specified_exit_code_has_one_test() {
        assert_eq!(Exit::Accepted.code(), 0);
        assert_eq!(Exit::Refused.code(), 1);
        assert_eq!(Exit::Usage.code(), 2);
        assert_eq!(Exit::Input.code(), 3);
        assert_eq!(Exit::NoVerdict.code(), 4);
    }
}
