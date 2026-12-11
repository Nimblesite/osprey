// [ERR-MODEL-SEVEN-EXAMPLES] Go's spelling of `try a * b + intDiv(c, d) ?: 0`.
// Go wraps silently on overflow and panics on a zero divisor, so every check is written by hand.
package main

import (
	"fmt"
	"math"
	"math/bits"
	"time"
)

const n = 100_000_000

func mulOverflows(a, b int64) (int64, bool) {
	hi, lo := bits.Mul64(uint64(a), uint64(b))
	// Signed correction of the unsigned high word.
	if a < 0 {
		hi -= uint64(b)
	}
	if b < 0 {
		hi -= uint64(a)
	}
	p := int64(lo)
	return p, int64(hi) != p>>63
}

func price(a, b, c, d int64) int64 {
	p, over := mulOverflows(a, b)
	if over || d == 0 || (c == math.MinInt64 && d == -1) {
		return 0
	}
	q := c / d
	s := p + q
	if (p > 0 && q > 0 && s < 0) || (p < 0 && q < 0 && s >= 0) {
		return 0
	}
	return s
}

func main() {
	best := math.MaxFloat64
	var sum, zeros uint64
	for r := 0; r < 5; r++ {
		var x uint64 = 42
		sum, zeros = 0, 0
		t0 := time.Now()
		for i := 0; i < n; i++ {
			x = x*6364136223846793005 + 1442695040888963407
			a, b := int64(x)>>20, int64(x>>44)
			c, d := int64(x>>3), int64((x>>8)&1023)
			v := price(a, b, c, d)
			sum += uint64(v)
			if v == 0 {
				zeros++
			}
		}
		best = math.Min(best, time.Since(t0).Seconds())
	}
	fmt.Printf("%-22s %.2f ns/iter  sum=%d  zeros=%d\n", "go-hand-checks", best*1e9/n, sum, zeros)
}
