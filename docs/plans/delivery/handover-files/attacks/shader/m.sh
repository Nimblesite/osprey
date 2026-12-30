cd /tmp/atk/sh/r; R=src/toolchain/compiler/runtime; P=$R/gpu_fault_prelude.metal
SRC="$R/gpu_f64.metal $R/gpu_math64.metal $R/gpu_math_ext.metal $P $R/gpu_fault_rules_gen.h $R/gpu_device_lib.metal $R/gpu_quant_lib.metal"
cp $P /tmp/atk/sh/p0
t(){ cp /tmp/atk/sh/p0 $P; sed -i "$2" $P; cmp -s $P /tmp/atk/sh/p0 && [ "$1" != clean ] && echo "NOCHANGE $1"; bash scripts/make/gpu-shader-check.sh opencl $SRC > o 2>&1; echo "$1: exit $?"; cp /tmp/atk/sh/p0 $P; }
t clean ''
t uint64_uint 's/uint64_t ulong/uint64_t uint/'
t int64_int 's/int64_t long/int64_t int/'
t uint64_signed 's/uint64_t ulong/uint64_t long/'
t int64_unsigned 's/int64_t long/int64_t ulong/'
t uc_signed 's/value##UL/value##L/'
t ic_unsigned 's/value##L$/value##UL/'
t uc_narrow 's/value##UL/value##U/'
t min_gone '/INT64_MIN/d;/#ifndef/d'
t min_wrong 's/775807) - 1/775807)/'
t int64_double 's/int64_t long/int64_t double/'
t uc_double 's/value##UL/value##.0/'
t ic_uint 's/value##L$/value##U/'
t bool_int64 's/uint64_t ulong/uint64_t double/'
