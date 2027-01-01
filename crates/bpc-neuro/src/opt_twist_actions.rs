pub const OPT_TWIST_SAMPLES: [(&str, &str); 4] = [
    (
        "const_fold",
        "fn seed() -> i64 {\n    return 6 * 7\n}\n\nfn main() {\n    print_i64(seed())\n}\n",
    ),
    (
        "arithmetic",
        "fn poly(x: i64) -> i64 {\n    return x * 3 + 7 - x * 2\n}\n\nfn main() {\n    print_i64(poly(10))\n}\n",
    ),
    (
        "branch_pick",
        "fn pick(left: i64, right: i64) -> i64 {\n    if left > right {\n        return left - right\n    }\n    return right - left\n}\n\nfn main() {\n    print_i64(pick(4, 9))\n}\n",
    ),
    (
        "loop_sum",
        "fn work(n: i64[0..8]) -> i64 {\n    var acc: i64 = 0\n    for i in 0..n {\n        acc = acc + i * i\n    }\n    return acc\n}\n\nfn main() {\n    print_i64(work(5))\n}\n",
    ),
];
