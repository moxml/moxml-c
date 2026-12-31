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

cc -std=c11 -Wall -Wextra -Werror -Iinclude tests/c_api_test.c \
  -L"$libdir" -lmoxml_c -Wl,-rpath,"$libdir" -o /tmp/moxml-c-api-test
cc -std=c11 -Wall -Wextra -Werror -Iinclude tests/libxml2_compat_test.c \
  -L"$libdir" -lmoxml_c -Wl,-rpath,"$libdir" -o /tmp/moxml-libxml2-compat-test
c++ -std=c++17 -Wall -Wextra -Werror -Iinclude tests/cpp_api_test.cpp \
  -L"$libdir" -lmoxml_c -Wl,-rpath,"$libdir" -o /tmp/moxml-cpp-api-test

/tmp/moxml-c-api-test
/tmp/moxml-libxml2-compat-test
/tmp/moxml-cpp-api-test
echo "All moxml-c C/C++ tests PASS"
