pub const RELEASE_RUNTIME: &str = "define void @\"_RNvCs6dWlJzLIJ2Z_7___rustc17rust_begin_unwind\"(ptr %msg) noreturn #1 {\nentry:\n  call void @ExitProcess(i32 3)\n  unreachable\n}\n\ndefine void @\"_RNvCs6dWlJzLIJ2Z_7___rustc12___rust_abort\"() noreturn #1 {\nentry:\n  call void @ExitProcess(i32 3)\n  unreachable\n}\n\ndefine i32 @rust_eh_personality(i32 %a, i64 %b, ptr %c, ptr %d) #1 {\nentry:\n  ret i32 0\n}\n\ndefine ptr @memset(ptr %dst, i8 %val, i64 %n) #1 {\nentry:
  br label %loop
loop:
  %i = phi i64 [0, %entry], [%next, %body]
  %done = icmp sge i64 %i, %n
  br i1 %done, label %exit, label %body
body:
  %p = getelementptr i8, ptr %dst, i64 %i
  store volatile i8 %val, ptr %p, align 1
  %next = add i64 %i, 1
  br label %loop
exit:
  ret ptr %dst
}

define ptr @memcpy(ptr %dst, ptr %src, i64 %n) #1 {
entry:
  br label %loop
loop:
  %i = phi i64 [0, %entry], [%next, %body]
  %done = icmp sge i64 %i, %n
  br i1 %done, label %exit, label %body
body:
  %sp = getelementptr i8, ptr %src, i64 %i
  %byte = load volatile i8, ptr %sp, align 1
  %dp = getelementptr i8, ptr %dst, i64 %i
  store volatile i8 %byte, ptr %dp, align 1
  %next = add i64 %i, 1
  br label %loop
exit:
  ret ptr %dst
}

define ptr @memmove(ptr %dst, ptr %src, i64 %n) #1 {
entry:
  %forward = icmp ule ptr %dst, %src
  br i1 %forward, label %fwd, label %bwd
fwd:
  br label %floop
floop:
  %fi = phi i64 [0, %fwd], [%fnext, %fbody]
  %fdone = icmp sge i64 %fi, %n
  br i1 %fdone, label %exit, label %fbody
fbody:
  %sp = getelementptr i8, ptr %src, i64 %fi
  %byte = load volatile i8, ptr %sp, align 1
  %dp = getelementptr i8, ptr %dst, i64 %fi
  store volatile i8 %byte, ptr %dp, align 1
  %fnext = add i64 %fi, 1
  br label %floop
bwd:
  br label %bloop
bloop:
  %bi = phi i64 [%n, %bwd], [%bprev, %bbody]
  %bdone = icmp sle i64 %bi, 0
  br i1 %bdone, label %exit, label %bbody
bbody:
  %bprev = sub i64 %bi, 1
  %bsp = getelementptr i8, ptr %src, i64 %bprev
  %bbyte = load volatile i8, ptr %bsp, align 1
  %bdp = getelementptr i8, ptr %dst, i64 %bprev
  store volatile i8 %bbyte, ptr %bdp, align 1
  br label %bloop
exit:
  ret ptr %dst
}

define i32 @memcmp(ptr %left, ptr %right, i64 %n) #1 {
entry:
  br label %loop
loop:
  %i = phi i64 [0, %entry], [%next, %step]
  %done = icmp sge i64 %i, %n
  br i1 %done, label %equal, label %body
body:
  %lp = getelementptr i8, ptr %left, i64 %i
  %a = load volatile i8, ptr %lp, align 1
  %rp = getelementptr i8, ptr %right, i64 %i
  %b = load volatile i8, ptr %rp, align 1
  %same = icmp eq i8 %a, %b
  br i1 %same, label %step, label %different
step:
  %next = add i64 %i, 1
  br label %loop
different:
  %aw = zext i8 %a to i32
  %bw = zext i8 %b to i32
  %less = icmp slt i32 %aw, %bw
  %pick = select i1 %less, i32 -1, i32 1
  ret i32 %pick
equal:
  ret i32 0
}

define i64 @strlen(ptr %text) #1 {
entry:
  br label %loop
loop:
  %i = phi i64 [0, %entry], [%next, %body]
  %p = getelementptr i8, ptr %text, i64 %i
  %ch = load volatile i8, ptr %p, align 1
  %zero = icmp eq i8 %ch, 0
  br i1 %zero, label %done, label %body
body:
  %next = add i64 %i, 1
  br label %loop
done:
  ret i64 %i
}

define i32 @strcmp(ptr %left, ptr %right) #1 {
entry:
  br label %loop
loop:
  %i = phi i64 [0, %entry], [%next, %step]
  %lp = getelementptr i8, ptr %left, i64 %i
  %a = load volatile i8, ptr %lp, align 1
  %rp = getelementptr i8, ptr %right, i64 %i
  %b = load volatile i8, ptr %rp, align 1
  %same = icmp eq i8 %a, %b
  br i1 %same, label %check, label %different
check:
  %zero = icmp eq i8 %a, 0
  br i1 %zero, label %equal, label %step
step:
  %next = add i64 %i, 1
  br label %loop
different:
  %aw = zext i8 %a to i32
  %bw = zext i8 %b to i32
  %less = icmp slt i32 %aw, %bw
  %pick = select i1 %less, i32 -1, i32 1
  ret i32 %pick
equal:
  ret i32 0
}";
