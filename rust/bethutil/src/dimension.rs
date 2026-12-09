#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Dimension {
    pub w: usize,
    pub h: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResizeRatio {
    pub ratio: u8,
    pub min: Dimension,
}

pub fn is_pow2(value: usize) -> bool {
    value != 0 && value.is_power_of_two()
}

pub fn upper_pow2(value: usize) -> usize {
    value
        .max(1)
        .checked_next_power_of_two()
        .unwrap_or(1usize << (usize::BITS - 1))
}

pub fn nearest_pow2(value: usize) -> usize {
    if value == 0 {
        return 0;
    }
    let upper = upper_pow2(value);
    let lower = upper / 2;
    if upper - value > value - lower {
        lower
    } else {
        upper
    }
}

pub fn sanitize_dimensions(
    mut dim: Dimension,
    ratio_threshold: u8,
    pow2_threshold: u8,
) -> Dimension {
    dim.w = dim.w.max(1);
    dim.h = dim.h.max(1);

    let compare_threshold = |num: usize, divisor: usize, threshold: u8| {
        (1.0 - num as f64 / divisor as f64).abs() < f64::from(threshold) / 100.0
    };

    if is_pow2(dim.w) && is_pow2(dim.h) {
        return dim;
    }

    if compare_threshold(dim.w, dim.h, ratio_threshold) {
        let nearest = nearest_pow2(dim.w.saturating_add(dim.h) / 2);
        dim.w = nearest;
        dim.h = nearest;
    }

    let nearest_w = nearest_pow2(dim.w);
    if compare_threshold(dim.w, nearest_w, pow2_threshold) {
        dim.w = nearest_w;
    }

    let nearest_h = nearest_pow2(dim.h);
    if compare_threshold(dim.h, nearest_h, pow2_threshold) {
        dim.h = nearest_h;
    }
    dim
}

pub fn scale_fit(number: usize, target: usize, number2: usize) -> (usize, usize) {
    let ratio = target as f64 / number as f64;
    ((number2 as f64 * ratio) as usize, target)
}

pub fn compute_resize_dimension(dim: Dimension, target: Dimension) -> Dimension {
    let mut dim = sanitize_dimensions(dim, 3, 3);

    if target.w == 0 || target.h == 0 {
        return dim;
    }

    if target > dim {
        return dim;
    }

    if is_pow2(dim.w) || is_pow2(dim.h) {
        let target_w = target.w.saturating_mul(2);
        let target_h = target.h.saturating_mul(2);
        while dim.w >= target_w && dim.h >= target_h {
            dim.w /= 2;
            dim.h /= 2;
        }
        return dim;
    }

    let cur_ratio = dim.h.saturating_mul(1000) / dim.w;
    let target_ratio = target.h.saturating_mul(1000) / target.w;
    if cur_ratio == target_ratio {
        return target;
    }

    let max_ratio = (target.w as f64 / dim.w as f64).max(target.h as f64 / dim.h as f64);
    sanitize_dimensions(
        Dimension {
            w: (dim.w as f64 * max_ratio) as usize,
            h: (dim.h as f64 * max_ratio) as usize,
        },
        3,
        3,
    )
}

pub fn compute_resize_dimension_ratio(dim: Dimension, args: ResizeRatio) -> Dimension {
    if args.ratio == 0 {
        return sanitize_dimensions(dim, 3, 3);
    }
    let ratio = f64::from(args.ratio);
    let mut target = sanitize_dimensions(
        Dimension {
            w: (dim.w as f64 / ratio).round() as usize,
            h: (dim.h as f64 / ratio).round() as usize,
        },
        3,
        3,
    );

    if target.w < args.min.w {
        let (height, width) = scale_fit(target.w, args.min.w, target.h);
        target.w = width;
        target.h = height;
    }
    if target.h < args.min.h {
        let (width, height) = scale_fit(target.h, args.min.h, target.w);
        target.w = width;
        target.h = height;
    }

    target = sanitize_dimensions(target, 3, 3);
    compute_resize_dimension(dim, target)
}

pub fn optimal_mip_count(dim: Dimension) -> usize {
    let largest = dim.w.max(dim.h).max(1);
    (usize::BITS - largest.leading_zeros()) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_resize_policy_cases_are_preserved() {
        assert_eq!(
            sanitize_dimensions(Dimension { w: 504, h: 516 }, 3, 3),
            Dimension { w: 512, h: 512 }
        );
        assert_eq!(
            sanitize_dimensions(Dimension { w: 98, h: 101 }, 3, 3),
            Dimension { w: 128, h: 128 }
        );
        assert_eq!(
            sanitize_dimensions(Dimension { w: 144, h: 200 }, 3, 3),
            Dimension { w: 144, h: 200 }
        );
        assert_eq!(
            compute_resize_dimension_ratio(
                Dimension { w: 700, h: 900 },
                ResizeRatio {
                    ratio: 2,
                    min: Dimension { w: 512, h: 512 }
                }
            ),
            Dimension { w: 512, h: 658 }
        );
        assert_eq!(optimal_mip_count(Dimension { w: 2048, h: 1024 }), 12);
        assert_eq!(optimal_mip_count(Dimension { w: 0, h: 0 }), 1);
    }
}
