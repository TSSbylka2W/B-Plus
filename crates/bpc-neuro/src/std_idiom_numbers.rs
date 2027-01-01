use super::push;

pub(super) fn add_numbers(out: &mut Vec<(String, String)>) {
    let types = ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"];
    let ops = ["checked_add", "checked_sub", "checked_mul", "checked_div"];
    let bit_types = ["u8", "u16", "u32", "u64", "usize"];
    let bit_ops = [
        "count_ones",
        "count_zeros",
        "leading_zeros",
        "trailing_zeros",
        "reverse_bits",
        "swap_bytes",
    ];
    for index in 0..32_usize {
        let ty = types[index % 8];
        let op = ops[index % 4];
        let code = format!(
            "pub fn safe_op_{index}(a: {ty}, b: {ty}) -> Option<{ty}> {{\n    a.{op}(b)\n}}\n"
        );
        push(
            out,
            &format!("pub fn safe_op_{index}(a: {ty}, b: {ty}) -> Option<{ty}>"),
            &format!("{ty} {op} returning Option on overflow"),
            code,
        );
        let sat_op = ops[index % 3].replace("checked_", "saturating_");
        let code = format!(
            "pub fn sat_op_{index}(a: {ty}, b: {ty}) -> {ty} {{\n    a.{sat_op}(b)\n}}\n"
        );
        push(
            out,
            &format!("pub fn sat_op_{index}(a: {ty}, b: {ty}) -> {ty}"),
            &format!("{ty} {sat_op} clamping on overflow"),
            code,
        );
        let wrap_op = ops[index % 3].replace("checked_", "wrapping_");
        let code = format!(
            "pub fn wrap_op_{index}(a: {ty}, b: {ty}) -> {ty} {{\n    a.{wrap_op}(b)\n}}\n"
        );
        push(
            out,
            &format!("pub fn wrap_op_{index}(a: {ty}, b: {ty}) -> {ty}"),
            &format!("{ty} {wrap_op} wrapping arithmetic"),
            code,
        );
        let bit_ty = bit_types[index % 5];
        let bit_op = bit_ops[index % 6];
        let bit_ret = if bit_op == "reverse_bits" || bit_op == "swap_bytes" {
            bit_ty
        } else {
            "u32"
        };
        let code = format!(
            "pub fn bit_op_{index}(value: {bit_ty}) -> {bit_ret} {{\n    value.{bit_op}()\n}}\n"
        );
        push(
            out,
            &format!("pub fn bit_op_{index}(value: {bit_ty}) -> {bit_ret}"),
            &format!("bit operation {bit_op} on {bit_ty}"),
            code,
        );
    }
}
