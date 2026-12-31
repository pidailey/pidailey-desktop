#include "consent_fence.hpp"
#include <cassert>
using namespace pidailey_consent_probe;

// Pure test of reducer only. No actual button simulation or account.
int main(){
    { Fence f(100); assert(!f.final_accept(kAllow,true,101,true,false)); }
    { Fence f(100); assert(f.button(kAllow,101,true,false));assert(f.final_accept(kAllow,true,102,true,false)); }
    { Fence f(100); assert(!f.button(kCancel,101,true,false));assert(!f.final_accept(kAllow,true,102,true,false)); }
    { Fence f(100); assert(!f.button(kAllow,100+kLimitMs,true,false));assert(!f.final_accept(kAllow,true,102,true,false)); }
    { Fence f(100); assert(!f.button(kAllow,101,false,false));assert(!f.final_accept(kAllow,true,102,true,false)); }
    { Fence f(100); assert(!f.button(kAllow,101,true,true));assert(!f.final_accept(kAllow,true,102,true,false)); }
    { Fence f(100); assert(f.button(kAllow,101,true,false));f.cancel();assert(!f.final_accept(kAllow,true,102,true,false)); }
    { Fence f(100); assert(f.button(kAllow,101,true,false));assert(!f.final_accept(kAllow,true,102,true,true)); }
    { Fence f(100); assert(f.button(kAllow,101,true,false));assert(!f.final_accept(kCancel,true,102,true,false)); }
    { Fence f(100); assert(f.button(kAllow,101,true,false));assert(!f.final_accept(kAllow,false,102,true,false)); }
    { Fence f(100); assert(f.button(kAllow,101,true,false));assert(!f.button(kAllow,102,true,false));assert(!f.final_accept(kAllow,true,103,true,false)); }
    { Fence f(100); assert(!f.button(kAllow,99,true,false)); }
    return 0;
}
