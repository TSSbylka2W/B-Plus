// Longest Collatz chain for n < 1_000_000
#include <cstdio>
#include <cstdint>

int main() {
    int64_t best = 0;
    for (int64_t n = 1; n < 1000000; ++n) {
        int64_t x = n;
        int64_t len = 1;
        while (x != 1) {
            x = (x % 2 == 0) ? x / 2 : 3 * x + 1;
            ++len;
        }
        if (len > best) best = len;
    }
    std::printf("%lld\n", static_cast<long long>(best));
    return 0;
}
