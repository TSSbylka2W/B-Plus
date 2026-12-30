use super::float_domain::FloatInterval;

    #[test]
    fn arithmetic_and_join_are_consistent() {
        let left = FloatInterval::from_f64(2.0);
        let right = FloatInterval::from_f64(4.0);
        assert_eq!(left.add(&right).exact_value(), Some(6.0));
        assert_eq!(left.divide(&right).exact_value(), Some(0.5));
        let zero = FloatInterval::from_f64(0.0);
        assert!(zero.definitely_zero());
        let bad = left.divide(&zero);
        assert!(bad.may_be_nonfinite() || bad.may_nan);
        let wide = left.join(&right);
        assert!(wide.lo <= 2.0 && wide.hi >= 4.0);
    }
