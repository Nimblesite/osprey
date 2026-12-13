; [ERR-MODEL-SEVEN] Hand-written LLVM IR: the lowering rules 2, 3, 6, 7 and 12 call for,
; written in the shape of the Osprey compiler's optimized output (heap blocks from
; @osp_alloc, freed by @osp_release). The compiler does not emit this yet.
;
; Result<int, ArithFault> block, 24 bytes: value @0, tag @8 (0 Success, 1 Error),
; error @16 = ArithFault.kind (0 Overflow, 1 DivideByZero, 2 RemainderByZero).
;
;   fn share(total, parts) = intDiv(total, parts)
;   fn blend(a, b, c, d)   = intDiv(a * b + c, d - a) % (b + c)
;   (the `%` is its own function, remainder_try, so its edge cases are proved directly)
;   fn blendOrZero(a, b, c, d) = try blend(a, b, c, d) ?: 0
;   fn report(a, b, c, d) = match try blend(a, b, c, d) {
;       Success { value } => value
;       Error { message: error } => match error.kind { Overflow => -1  DivideByZero => -2  RemainderByZero => -3 }
;   }
;
; `try e` lowers to e's operations with one exit per fault: no handler frame, no jump
; off the stack, and no operand is ever invented for an operator that failed.

declare ptr @osp_alloc(i64)
declare void @osp_release(ptr)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64)
declare { i64, i1 } @llvm.ssub.with.overflow.i64(i64, i64)
declare { i64, i1 } @llvm.smul.with.overflow.i64(i64, i64)

; try share(total, parts)
define ptr @share_try(i64 %total, i64 %parts) {
entry:
  %zero = icmp eq i64 %parts, 0
  br i1 %zero, label %fault, label %notzero
notzero:
  %least = icmp eq i64 %total, -9223372036854775808
  br i1 %least, label %leastnum, label %ok
leastnum:
  %minusone = icmp eq i64 %parts, -1
  br i1 %minusone, label %fault, label %ok
ok:
  %q = sdiv i64 %total, %parts
  %r = call ptr @osp_alloc(i64 24)
  store i64 %q, ptr %r, align 8
  %rtag = getelementptr i8, ptr %r, i64 8
  store i64 0, ptr %rtag, align 8
  ret ptr %r
fault:
  %kind = phi i64 [ 1, %entry ], [ 0, %leastnum ]
  %f = call ptr @osp_alloc(i64 24)
  %ftag = getelementptr i8, ptr %f, i64 8
  store i64 1, ptr %ftag, align 8
  %ferr = getelementptr i8, ptr %f, i64 16
  store i64 %kind, ptr %ferr, align 8
  ret ptr %f
}

; try blend(a, b, c, d), operators evaluated left to right; the first fault ends it.
define ptr @blend_try(i64 %a, i64 %b, i64 %c, i64 %d) {
entry:
  %m = call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %a, i64 %b)
  %mo = extractvalue { i64, i1 } %m, 1
  br i1 %mo, label %fault, label %sum
sum:
  %mv = extractvalue { i64, i1 } %m, 0
  %s = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %mv, i64 %c)
  %so = extractvalue { i64, i1 } %s, 1
  br i1 %so, label %fault, label %diff
diff:
  %sv = extractvalue { i64, i1 } %s, 0
  %e = call { i64, i1 } @llvm.ssub.with.overflow.i64(i64 %d, i64 %a)
  %eo = extractvalue { i64, i1 } %e, 1
  br i1 %eo, label %fault, label %divisor
divisor:
  %ev = extractvalue { i64, i1 } %e, 0
  %ez = icmp eq i64 %ev, 0
  br i1 %ez, label %fault, label %quotient
quotient:
  %sleast = icmp eq i64 %sv, -9223372036854775808
  br i1 %sleast, label %quotleast, label %divide
quotleast:
  %eminus = icmp eq i64 %ev, -1
  br i1 %eminus, label %fault, label %divide
divide:
  %q = sdiv i64 %sv, %ev
  %n = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %b, i64 %c)
  %no = extractvalue { i64, i1 } %n, 1
  br i1 %no, label %fault, label %modulus
modulus:
  %nv = extractvalue { i64, i1 } %n, 0
  %t = call ptr @remainder_try(i64 %q, i64 %nv)
  ret ptr %t
fault:
  %kind = phi i64 [ 0, %entry ], [ 0, %sum ], [ 0, %diff ], [ 1, %divisor ], [ 0, %quotleast ], [ 0, %divide ]
  %f = call ptr @osp_alloc(i64 24)
  %ftag = getelementptr i8, ptr %f, i64 8
  store i64 1, ptr %ftag, align 8
  %ferr = getelementptr i8, ptr %f, i64 16
  store i64 %kind, ptr %ferr, align 8
  ret ptr %f
}

; try q % n: a zero divisor is RemainderByZero; MIN % -1 is 0, never a fault.
define ptr @remainder_try(i64 %q, i64 %n) {
entry:
  %nz = icmp eq i64 %n, 0
  br i1 %nz, label %fault, label %modsign
modsign:
  %nminus = icmp eq i64 %n, -1
  br i1 %nminus, label %ok, label %remainder
remainder:
  %qq = sdiv i64 %q, %n
  %back = mul i64 %qq, %n
  %rem = sub i64 %q, %back
  br label %ok
ok:
  %v = phi i64 [ 0, %modsign ], [ %rem, %remainder ]
  %r = call ptr @osp_alloc(i64 24)
  store i64 %v, ptr %r, align 8
  %rtag = getelementptr i8, ptr %r, i64 8
  store i64 0, ptr %rtag, align 8
  ret ptr %r
fault:
  %f = call ptr @osp_alloc(i64 24)
  %ftag = getelementptr i8, ptr %f, i64 8
  store i64 1, ptr %ftag, align 8
  %rerr = getelementptr i8, ptr %f, i64 16
  store i64 2, ptr %rerr, align 8
  ret ptr %f
}

; try blend(a, b, c, d) ?: 0   -- the fallback is reached only on the Error edge.
define i64 @blendOrZero(i64 %a, i64 %b, i64 %c, i64 %d) {
entry:
  %r = call ptr @blend_try(i64 %a, i64 %b, i64 %c, i64 %d)
  %tagp = getelementptr i8, ptr %r, i64 8
  %tag = load i64, ptr %tagp, align 8
  %isok = icmp eq i64 %tag, 0
  br i1 %isok, label %success, label %join
success:
  %v = load i64, ptr %r, align 8
  br label %join
join:
  %x = phi i64 [ %v, %success ], [ 0, %entry ]
  call void @osp_release(ptr %r)
  ret i64 %x
}

; match try blend(a, b, c, d) { ... every ArithFault kind named, no catch-all ... }
define i64 @report(i64 %a, i64 %b, i64 %c, i64 %d) {
entry:
  %r = call ptr @blend_try(i64 %a, i64 %b, i64 %c, i64 %d)
  %tagp = getelementptr i8, ptr %r, i64 8
  %tag = load i64, ptr %tagp, align 8
  %isok = icmp eq i64 %tag, 0
  br i1 %isok, label %success, label %failure
success:
  %v = load i64, ptr %r, align 8
  br label %join
failure:
  %errp = getelementptr i8, ptr %r, i64 16
  %kind = load i64, ptr %errp, align 8
  switch i64 %kind, label %impossible [
    i64 0, label %overflow
    i64 1, label %divzero
    i64 2, label %remzero
  ]
overflow:
  br label %join
divzero:
  br label %join
remzero:
  br label %join
impossible:
  unreachable
join:
  %x = phi i64 [ %v, %success ], [ -1, %overflow ], [ -2, %divzero ], [ -3, %remzero ]
  call void @osp_release(ptr %r)
  ret i64 %x
}

; ---------------------------------------------------------------------------------
; Rule 7: an ordinary sum payload in Result. A case with a payload is a boxed block.
;
;   type LoadError = Fault { fault: ArithFault } | Parse { at: int }
;   fn load(raw, parts) = if raw < 0 { Error { message: Parse { at: raw } } }
;                         else { mapError(try intDiv(raw, parts), fn(f) => Fault { fault: f }) }
;   fn describe(raw, parts) = match load(raw, parts) {
;       Success { value } => value
;       Error { message: error } => match error {
;           Fault { fault } => match fault.kind { Overflow => -1  DivideByZero => -2  RemainderByZero => -3 }
;           Parse { at: _ } => -4
;       }
;   }
;
; Result<int, LoadError> block: value @0, tag @8, error @16 = pointer to a LoadError block.
; LoadError block, 16 bytes: case @0 (0 Fault, 1 Parse), payload @8 (ArithFault.kind or at).

define ptr @load(i64 %raw, i64 %parts) {
entry:
  %negative = icmp slt i64 %raw, 0
  br i1 %negative, label %parse, label %divide
parse:
  %pe = call ptr @osp_alloc(i64 16)
  store i64 1, ptr %pe, align 8
  %pat = getelementptr i8, ptr %pe, i64 8
  store i64 %raw, ptr %pat, align 8
  br label %fail
divide:
  %inner = call ptr @share_try(i64 %raw, i64 %parts)
  %itagp = getelementptr i8, ptr %inner, i64 8
  %itag = load i64, ptr %itagp, align 8
  %iok = icmp eq i64 %itag, 0
  br i1 %iok, label %passed, label %wrap
passed:
  ret ptr %inner
wrap:
  %ikindp = getelementptr i8, ptr %inner, i64 16
  %ikind = load i64, ptr %ikindp, align 8
  call void @osp_release(ptr %inner)
  %fe = call ptr @osp_alloc(i64 16)
  store i64 0, ptr %fe, align 8
  %fkind = getelementptr i8, ptr %fe, i64 8
  store i64 %ikind, ptr %fkind, align 8
  br label %fail
fail:
  %err = phi ptr [ %pe, %parse ], [ %fe, %wrap ]
  %r = call ptr @osp_alloc(i64 24)
  %rtag = getelementptr i8, ptr %r, i64 8
  store i64 1, ptr %rtag, align 8
  %rerr = getelementptr i8, ptr %r, i64 16
  store ptr %err, ptr %rerr, align 8
  ret ptr %r
}

define i64 @describe(i64 %raw, i64 %parts) {
entry:
  %r = call ptr @load(i64 %raw, i64 %parts)
  %tagp = getelementptr i8, ptr %r, i64 8
  %tag = load i64, ptr %tagp, align 8
  %isok = icmp eq i64 %tag, 0
  br i1 %isok, label %success, label %failure
success:
  %v = load i64, ptr %r, align 8
  call void @osp_release(ptr %r)
  ret i64 %v
failure:
  %errp = getelementptr i8, ptr %r, i64 16
  %err = load ptr, ptr %errp, align 8
  %case = load i64, ptr %err, align 8
  switch i64 %case, label %impossible [
    i64 0, label %fault
    i64 1, label %parsed
  ]
fault:
  %kindp = getelementptr i8, ptr %err, i64 8
  %kind = load i64, ptr %kindp, align 8
  switch i64 %kind, label %impossible [
    i64 0, label %overflow
    i64 1, label %divzero
    i64 2, label %remzero
  ]
overflow:
  br label %join
divzero:
  br label %join
remzero:
  br label %join
parsed:
  br label %join
impossible:
  unreachable
join:
  %x = phi i64 [ -1, %overflow ], [ -2, %divzero ], [ -3, %remzero ], [ -4, %parsed ]
  call void @osp_release(ptr %err)
  call void @osp_release(ptr %r)
  ret i64 %x
}

; ---------------------------------------------------------------------------------
; Rule 12: code with `div` runs in a fiber with a deadline.
;
;   fn collatz(x, k) = if x == 1 { k }                       // row: div (no decreasing argument)
;       else if x % 2 == 1 { collatz(wrapAdd(wrapMul(x, 3), 1), wrapAdd(k, 1)) }
;       else { collatz(x / 2, wrapAdd(k, 1)) }
;   fn steps(n) = match await(spawn(deadline: d) collatz(n, 0)) {
;       Success { value } => value
;       Error { message: DeadlineExceeded } => -1
;   }
;
; The fiber context holds the runtime's tick @0 and the deadline @8. The tail call is a
; loop, and its header polls: a tick at or past the deadline takes the expiry edge. The
; scheduler and the ticker are runtime C, outside this IR; @steps calls the body directly
; where the runtime would resume it on a fiber.
; Result<int, DeadlineExceeded> block: value @0, tag @8, error @16 = 0 (the one case).

define ptr @collatz_deadline(i64 %n, ptr %ctx) {
entry:
  %dlp = getelementptr i8, ptr %ctx, i64 8
  br label %head
head:
  %x = phi i64 [ %n, %entry ], [ %up, %odd ], [ %half, %even ]
  %k = phi i64 [ 0, %entry ], [ %k1, %odd ], [ %k2, %even ]
  %tick = load atomic i64, ptr %ctx monotonic, align 8
  %deadline = load i64, ptr %dlp, align 8
  %live = icmp ult i64 %tick, %deadline
  br i1 %live, label %body, label %expired
body:
  %isone = icmp eq i64 %x, 1
  br i1 %isone, label %done, label %step
step:
  %low = and i64 %x, 1
  %isodd = icmp eq i64 %low, 1
  br i1 %isodd, label %odd, label %even
odd:
  %triple = mul i64 %x, 3
  %up = add i64 %triple, 1
  %k1 = add i64 %k, 1
  br label %head
even:
  %half = sdiv i64 %x, 2
  %k2 = add i64 %k, 1
  br label %head
done:
  %r = call ptr @osp_alloc(i64 24)
  store i64 %k, ptr %r, align 8
  %rtag = getelementptr i8, ptr %r, i64 8
  store i64 0, ptr %rtag, align 8
  ret ptr %r
expired:
  %f = call ptr @osp_alloc(i64 24)
  %etag = getelementptr i8, ptr %f, i64 8
  store i64 1, ptr %etag, align 8
  %ferr = getelementptr i8, ptr %f, i64 16
  store i64 0, ptr %ferr, align 8
  ret ptr %f
}

define i64 @steps(i64 %n, ptr %ctx) {
entry:
  %r = call ptr @collatz_deadline(i64 %n, ptr %ctx)
  %tagp = getelementptr i8, ptr %r, i64 8
  %tag = load i64, ptr %tagp, align 8
  %isok = icmp eq i64 %tag, 0
  br i1 %isok, label %success, label %join
success:
  %v = load i64, ptr %r, align 8
  br label %join
join:
  %x = phi i64 [ %v, %success ], [ -1, %entry ]
  call void @osp_release(ptr %r)
  ret i64 %x
}
