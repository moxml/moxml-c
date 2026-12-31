#!/usr/bin/env bash
# Build moxml-c and run the C, C++ and libxml2-compat tests.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build
mode=${1:-debug}
libdir="$PWD/target/$mode"
if [ ! -d "$libdir" ]; then
  libdir="$PWD/target/debug"
fi

cc_bin=${CC:-cc}
cxx_bin=${CXX:-c++}
extra_cflags=${MOXML_C_EXTRA_CFLAGS:-}
extra_cxxflags=${MOXML_C_EXTRA_CXXFLAGS:-}
extra_ldflags=${MOXML_C_EXTRA_LDFLAGS:-}

$cc_bin -std=c11 -Wall -Wextra -Werror -Iinclude $extra_cflags tests/c_api_test.c \
  -L"$libdir" -lmoxml_c -Wl,-rpath,"$libdir" $extra_ldflags -o /tmp/moxml-c-api-test
$cc_bin -std=c11 -Wall -Wextra -Werror -Iinclude $extra_cflags tests/libxml2_compat_test.c \
  -L"$libdir" -lmoxml_c -Wl,-rpath,"$libdir" $extra_ldflags -o /tmp/moxml-libxml2-compat-test
$cxx_bin -std=c++17 -Wall -Wextra -Werror -Iinclude $extra_cxxflags tests/cpp_api_test.cpp \
  -L"$libdir" -lmoxml_c -Wl,-rpath,"$libdir" $extra_ldflags -o /tmp/moxml-cpp-api-test

/tmp/moxml-c-api-test
/tmp/moxml-libxml2-compat-test
/tmp/moxml-cpp-api-test
echo "All moxml-c C/C++ tests PASS"
