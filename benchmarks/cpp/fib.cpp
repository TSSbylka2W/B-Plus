// fib(32) — recursive, int64_t
#include <cstdio>
#include <cstdint>

static int64_t fib(int64_t n) {
    if (n <= 1) return n;
    return fib(n - 1) + fib(n - 2);
}

int main() {
    std::printf("%lld\n", static_cast<long long>(fib(32)));
    return 0;
}
