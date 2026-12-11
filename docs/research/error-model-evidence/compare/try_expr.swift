// [ERR-MODEL-SEVEN-EXAMPLES] Swift's spelling of `try a * b + intDiv(c, d) ?: 0`.
// Plain `a * b` traps the process on overflow, so recovery needs the ReportingOverflow family.
import Foundation

let n: UInt64 = 100_000_000

@inline(__always)
func price(_ a: Int64, _ b: Int64, _ c: Int64, _ d: Int64) -> Int64 {
    let (p, mulOverflow) = a.multipliedReportingOverflow(by: b)
    if mulOverflow || d == 0 { return 0 }
    let (q, divOverflow) = c.dividedReportingOverflow(by: d)
    if divOverflow { return 0 }
    let (s, addOverflow) = p.addingReportingOverflow(q)
    return addOverflow ? 0 : s
}

var best = Double.greatestFiniteMagnitude
var sum: UInt64 = 0
var zeros: UInt64 = 0
for _ in 0..<5 {
    var x: UInt64 = 42
    sum = 0
    zeros = 0
    let t0 = DispatchTime.now().uptimeNanoseconds
    for _ in 0..<n {
        x = x &* 6364136223846793005 &+ 1442695040888963407
        let a = Int64(bitPattern: x) >> 20, b = Int64(bitPattern: x >> 44)
        let c = Int64(bitPattern: x >> 3), d = Int64(bitPattern: (x >> 8) & 1023)
        let v = price(a, b, c, d)
        sum = sum &+ UInt64(bitPattern: v)
        zeros += v == 0 ? 1 : 0
    }
    best = min(best, Double(DispatchTime.now().uptimeNanoseconds - t0) * 1e-9)
}
print(String(format: "swift-reporting        %.2f ns/iter  sum=%llu  zeros=%llu", best * 1e9 / Double(n), sum, zeros))
