#pragma once
#include <cstdint>

// Synthetic native consent state only. Not account/session authorization.
// A production caller must also possess fresh exact owner Full authority,
// verify actual app window and recheck authority after dialog response.
namespace pidailey_consent_probe {
constexpr int kAllow = 1001;
constexpr int kCancel = 2;    // IDCANCEL
constexpr std::uint64_t kLimitMs = 55000;
class Fence {
    std::uint64_t started_;
    bool cancelled_ = false;
    bool seen_allow_ = false;
public:
    explicit Fence(std::uint64_t started) : started_(started) {}
    bool eligible(std::uint64_t now, bool owner_visible, bool revoked) const noexcept {
        return !cancelled_ && owner_visible && !revoked && now >= started_ && now - started_ < kLimitMs;
    }
    void cancel() noexcept { cancelled_ = true; }
    bool button(int id, std::uint64_t now, bool owner_visible, bool revoked) noexcept {
        if (id != kAllow || seen_allow_ || !eligible(now, owner_visible, revoked)) {
            cancel();
            return false;
        }
        seen_allow_ = true;
        return true;
    }
    bool final_accept(int selected, bool native_ok, std::uint64_t now, bool owner_visible, bool revoked) const noexcept {
        return native_ok && selected==kAllow && seen_allow_ && eligible(now,owner_visible,revoked);
    }
};
}
