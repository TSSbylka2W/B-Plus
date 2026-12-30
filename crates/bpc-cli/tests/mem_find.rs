mod support;
use support::check_case;

const FIND_SOURCE: &str = r#"fn find(text: string, pattern: string) -> i64 {
    return mem_find_pattern(text: text as i64, text_length: strlen(text), pattern: pattern as i64, pattern_length: strlen(pattern))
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

const BUFFER_SOURCE: &str = r#"#[init_alloc]
fn allocate_buffer() -> i64 {
    return mem_alloc(64)
}
fn write_byte(addr: i64, offset: i64, value: i64) -> i64 {
    let status: i64 = mem_write_u8(addr: addr, offset: offset, value: value)
    if status < 0 {
        print_i64(status)
    }
    return addr
}
fn main() {
    var base: i64 = allocate_buffer()
    if base == 0 {
        print_i64(base)
        let null_freed: i64 = mem_free(base)
        return
    }
    let memset_status: i64 = mem_set(dst: base, value: 97, len: 48)
    if memset_status < 0 {
        print_i64(memset_status)
    }
    base = write_byte(addr: base, offset: 18, value: 110)
    base = write_byte(addr: base, offset: 19, value: 101)
    base = write_byte(addr: base, offset: 20, value: 101)
    base = write_byte(addr: base, offset: 21, value: 100)
    base = write_byte(addr: base, offset: 22, value: 108)
    base = write_byte(addr: base, offset: 23, value: 101)
    print_i64(mem_find_pattern(text: base, text_length: 48, pattern: "needle" as i64, pattern_length: 6))
    print_i64(mem_find_pattern(text: base, text_length: 48, pattern: "aaneedle" as i64, pattern_length: 8))
    print_i64(mem_find_pattern(text: base, text_length: 48, pattern: "needleX" as i64, pattern_length: 7))
    print_i64(mem_find_pattern(text: base, text_length: 48, pattern: "a" as i64, pattern_length: 1))
    let freed: i64 = mem_free(base)
    if freed < 0 {
        print_i64(freed)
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
