best = 0
for n in range(1, 1_000_000):
    x = n
    length = 1
    while x != 1:
        if x % 2 == 0:
            x //= 2
        else:
            x = 3 * x + 1
        length += 1
    if length > best:
        best = length
print(best)
