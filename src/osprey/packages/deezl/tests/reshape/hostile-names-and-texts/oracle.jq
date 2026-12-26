[.[] | select(.gift) | {type: .status, select: .id, match: .gift, note: "${1 + 1} \\n \\ {n} {d} $ { } ${print 1}"}]
