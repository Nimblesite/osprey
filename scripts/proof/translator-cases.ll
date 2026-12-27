; The cases of translator-cases.sh: one function for each thing clang writes that
; ir_lean takes beyond the compiler's own code.
@tls = internal thread_local global i64 5, align 8

define i64 @nneg(i32 %0) {
  %2 = zext nneg i32 %0 to i64
  ret i64 %2
}

define i64 @alive() {
  %1 = alloca i64, align 8
  call void @llvm.lifetime.start.p0(i64 8, ptr %1)
  store i64 7, ptr %1, align 8, !tbaa !0
  %2 = load i64, ptr %1, align 8, !tbaa !0
  call void @llvm.lifetime.end.p0(i64 8, ptr %1)
  ret i64 %2
}

define i64 @ended() {
  %1 = alloca i64, align 8
  call void @llvm.lifetime.start.p0(i64 8, ptr %1)
  store i64 7, ptr %1, align 8
  call void @llvm.lifetime.end.p0(i64 8, ptr %1)
  %2 = load i64, ptr %1, align 8
  ret i64 %2
}

define i64 @started_again() {
  %1 = alloca i64, align 8
  call void @llvm.lifetime.start.p0(i64 8, ptr %1)
  store i64 7, ptr %1, align 8
  call void @llvm.lifetime.end.p0(i64 8, ptr %1)
  call void @llvm.lifetime.start.p0(i64 8, ptr %1)
  %2 = load i64, ptr %1, align 8
  ret i64 %2
}

define i64 @of_thread() {
  %1 = call ptr @llvm.threadlocal.address.p0(ptr @tls)
  %2 = load i64, ptr %1, align 8
  ret i64 %2
}

define i64 @count(i64 %0) {
  br label %2

2:
  %3 = phi i64 [ 0, %1 ], [ %4, %2 ]
  %4 = add nsw i64 %3, 1
  %5 = icmp slt i64 %4, %0
  br i1 %5, label %2, label %6, !llvm.loop !3

6:
  ret i64 %4
}

declare void @llvm.lifetime.start.p0(i64, ptr)
declare void @llvm.lifetime.end.p0(i64, ptr)
declare ptr @llvm.threadlocal.address.p0(ptr)

!0 = !{!1, !1, i64 0}
!1 = !{!"long", !2, i64 0}
!2 = !{!"Simple C/C++ TBAA"}
!3 = distinct !{!3, !4}
!4 = !{!"llvm.loop.mustprogress"}
