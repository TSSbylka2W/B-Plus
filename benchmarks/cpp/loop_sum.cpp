// Tight integer loop: checksum of squares modulo 97 over 1..20_000_000.
// The modulo keeps the compiler from folding the loop into a closed form.
#include <cstdio>
#include <cstdint>

int main() {
    constexpr int64_t n = 20000000;
    int64_t sum = 0;
    for (int64_t i = 1; i <= n; ++i) {
        int64_t sq = i * i;
        sum += sq % 97;
    }
    std::printf("%lld\n", static_cast<long long>(sum));
    return 0;
}
