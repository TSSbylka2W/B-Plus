mod support;
use support::check_case;

const FIND_SOURCE: &str = r#"fn find(text: string, pat: string) -> i64 {
    return mem_find_pattern(text as i64, strlen(text), pat as i64, strlen(pat))
}
fn main() {
    print_i64(find("hello world", "hello"))
    print_i64(find("hello world", "o w"))
    print_i64(find("hello world", "world"))
    print_i64(find("the quick brown fox jumps over the lazy dog", "quick"))
    print_i64(find("the quick brown fox jumps over the lazy dog", "the lazy"))
    print_i64(find("the quick brown fox jumps over the lazy dog", "z"))
    print_i64(find("0123456789abcdef0123456789abcdefXYZ", "fXYZ"))
    print_i64(find("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "aa"))
    print_i64(find("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaab", "ab"))
    print_i64(find("abc", "abcd"))
    print_i64(find("hello", ""))
    print_i64(find("", "a"))
    print_i64(find("abc", "abc"))
}
"#;

const BUFFER_SOURCE: &str = r#"fn main() {
    let base: i64 = mem_alloc(64)
    if base == 0 {
        print_i64(base)
    } else {
        let memset_status: i64 = mem_set(base, 97, 48)
        if memset_status < 0 {
            print_i64(memset_status)
        }
        let s0: i64 = mem_write_u8(base, 18, 110)
        if s0 < 0 {
            print_i64(s0)
        }
        let s1: i64 = mem_write_u8(base, 19, 101)
        if s1 < 0 {
            print_i64(s1)
        }
        let s2: i64 = mem_write_u8(base, 20, 101)
        if s2 < 0 {
            print_i64(s2)
        }
        let s3: i64 = mem_write_u8(base, 21, 100)
        if s3 < 0 {
            print_i64(s3)
        }
        let s4: i64 = mem_write_u8(base, 22, 108)
        if s4 < 0 {
            print_i64(s4)
        }
        let s5: i64 = mem_write_u8(base, 23, 101)
        if s5 < 0 {
            print_i64(s5)
        }
        print_i64(mem_find_pattern(base, 48, "needle" as i64, 6))
        print_i64(mem_find_pattern(base, 48, "aaneedle" as i64, 8))
        print_i64(mem_find_pattern(base, 48, "needleX" as i64, 7))
        print_i64(mem_find_pattern(base, 48, "a" as i64, 1))
        let freed: i64 = mem_free(base)
        if freed < 0 {
            print_i64(freed)
        }
    }
}
"#;

#[test]
fn mem_find_pattern_matches_across_backends() {
    let output = check_case("mem_find_literals", FIND_SOURCE);
    assert_eq!(output, "0\n4\n6\n4\n31\n37\n31\n0\n38\n-1\n-1\n-1\n0\n");
}

#[test]
fn mem_find_pattern_reads_dynamic_buffers() {
    let output = check_case("mem_find_buffer", BUFFER_SOURCE);
    assert_eq!(output, "18\n16\n-1\n0\n");
}
