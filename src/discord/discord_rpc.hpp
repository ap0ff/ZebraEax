// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.
#pragma once
#include <windows.h>
#include <string>
#include <thread>
#include <atomic>
#include <mutex>
#include <chrono>
#include <cstdio>

namespace discord {

struct DiscordActivity {
    std::string details;
    std::string state;
    std::string largeImage = OBFA("https://iili.io/ofsbu6l.png");
    std::string largeText  = OBFA("ZebraEax Audio Console \u00A9 AP0F");
    std::string smallImage = "";
    std::string smallText  = "";
    int64_t startTimestamp = 0;
};

class DiscordRPC {
public:
    static DiscordRPC& instance() {
        static DiscordRPC inst;
        return inst;
    }

    void start(const std::string& clientId = "") {
        if (m_running.load()) return;
        {
            std::lock_guard<std::mutex> lock(m_mutex);
            m_clientId = clientId.empty() ? std::string(OBFA("1575190620060778647")) : clientId;
        }
        if (!m_wakeEvt) m_wakeEvt = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        m_running = true;
        m_startTime = std::chrono::duration_cast<std::chrono::seconds>(
            std::chrono::system_clock::now().time_since_epoch()).count();
        m_activity.startTimestamp = m_startTime;
        m_thread = std::thread(&DiscordRPC::workerThread, this);
    }

    void stop() {
        if (!m_running.load()) return;
        m_running = false;
        if (m_wakeEvt) SetEvent(m_wakeEvt);
        if (m_thread.joinable()) {
            // Wake any synchronous pipe ReadFile before joining so `m_pipe` is never closed concurrently.
            CancelSynchronousIo(m_thread.native_handle());
            m_thread.join();
        }
        closePipe();
        if (m_wakeEvt) {
            CloseHandle(m_wakeEvt);
            m_wakeEvt = nullptr;
        }
    }

    void setEnabled(bool enabled) {
        if (m_enabled.load() == enabled) return;
        m_enabled = enabled;
        if (enabled) m_dirty = true;
        if (m_wakeEvt) SetEvent(m_wakeEvt);
    }

    bool isEnabled() const {
        return m_enabled.load();
    }

    void setClientId(const std::string& id) {
        if (id.empty()) return;
        {
            std::lock_guard<std::mutex> lock(m_mutex);
            if (id == m_clientId) return;
            m_clientId = id;
        }
        m_reconnectPending = true;
        if (m_wakeEvt) SetEvent(m_wakeEvt);
    }

    void setAssets(const std::string& largeImg, const std::string& largeTxt,
                   const std::string& smallImg, const std::string& smallTxt) {
        std::lock_guard<std::mutex> lock(m_mutex);
        if (!largeImg.empty()) m_activity.largeImage = largeImg;
        if (!largeTxt.empty()) m_activity.largeText = largeTxt;
        m_activity.smallImage = smallImg;
        m_activity.smallText = smallTxt;
        m_dirty = true;
        if (m_connected.load() && m_wakeEvt) SetEvent(m_wakeEvt);
    }

    void update(const std::wstring& room, const std::wstring& mask, int pan, int panMode) {
        std::string d = OBFA("AP0F ZebraEax \u2022 ") + narrow(room);
        std::string s;
        if (!mask.empty() && mask != OBFW(L"Neutral") && mask != OBFW(L"off") && mask != OBFW(L"X-Fi")) {
            s += OBFA("Mask: ") + narrow(mask) + OBFA(" | ");
        }
        if (panMode == 2) {
            s += OBFA("3D: 8D Orbit (\u21BB)");
        } else if (pan == 0) {
            s += OBFA("3D: Center (0%)");
        } else if (pan < 0) {
            s += OBFA("3D: ") + std::to_string(-pan) + OBFA("% Left (\u25C0)");
        } else {
            s += OBFA("3D: ") + std::to_string(pan) + OBFA("% Right (\u25B6)");
        }
        s += OBFA(" | \u00A9 AP0F");

        std::lock_guard<std::mutex> lock(m_mutex);
        m_activity.details = d;
        m_activity.state = s;
        m_dirty = true;
        if (m_connected.load() && m_wakeEvt) SetEvent(m_wakeEvt);
    }

    bool isConnected() const {
        return m_connected.load() && m_enabled.load();
    }

private:
    DiscordRPC() = default;
    ~DiscordRPC() { stop(); }

    std::string m_clientId{OBFA("1575190620060778647")};
    std::atomic<bool> m_running{false};
    std::atomic<bool> m_connected{false};
    std::atomic<bool> m_enabled{true};
    std::atomic<bool> m_dirty{true};
    std::atomic<bool> m_reconnectPending{false};
    std::thread m_thread;
    HANDLE m_pipe{INVALID_HANDLE_VALUE};
    HANDLE m_wakeEvt{nullptr};
    std::mutex m_mutex;
    DiscordActivity m_activity{OBFA("AP0F ZebraEax Audio Console"), OBFA("Dev: AP0F \u2022 All Rights Reserved"), OBFA("https://iili.io/ofsbu6l.png"), OBFA("ZebraEax by AP0F"), "", "", 0};
    int64_t m_startTime{0};

    static std::string narrow(const std::wstring& w) {
        if (w.empty()) return "";
        int size = WideCharToMultiByte(CP_UTF8, 0, w.c_str(), (int)w.size(), nullptr, 0, nullptr, nullptr);
        std::string res(size, 0);
        WideCharToMultiByte(CP_UTF8, 0, w.c_str(), (int)w.size(), &res[0], size, nullptr, nullptr);
        return res;
    }

    static std::string escapeJson(const std::string& in) {
        std::string out;
        out.reserve(in.size() + 8);
        for (char c : in) {
            if (c == '"') out += OBFA("\\\"");
            else if (c == '\\') out += OBFA("\\\\");
            else if (c == '\n') out += OBFA("\\n");
            else if (c == '\r') out += OBFA("\\r");
            else if (c == '\t') out += OBFA("\\t");
            else out += c;
        }
        return out;
    }

    void closePipe() {
        if (m_pipe != INVALID_HANDLE_VALUE) {
            CloseHandle(m_pipe);
            m_pipe = INVALID_HANDLE_VALUE;
        }
        m_connected = false;
    }

    static constexpr uint32_t MAX_IPC_PAYLOAD = 262144;

    HANDLE connectPipe() {
        wchar_t pipeName[64];
        for (int i = 0; i < 10; ++i) {
            swprintf_s(pipeName, 64, OBFW(L"\\\\.\\pipe\\discord-ipc-%d"), i);
            HANDLE h = CreateFileW(pipeName, GENERIC_READ | GENERIC_WRITE, 0, nullptr, OPEN_EXISTING,
                                   SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, nullptr);
            if (h != INVALID_HANDLE_VALUE) {
                return h;
            }
        }
        return INVALID_HANDLE_VALUE;
    }

    static bool writeExact(HANDLE pipe, const void* buf, uint32_t len) {
        const uint8_t* p = (const uint8_t*)buf;
        uint32_t off = 0;
        while (off < len) {
            DWORD written = 0;
            if (!WriteFile(pipe, p + off, len - off, &written, nullptr) || written == 0) return false;
            off += (uint32_t)written;
        }
        return true;
    }

    static bool readExact(HANDLE pipe, void* buf, uint32_t len) {
        uint8_t* p = (uint8_t*)buf;
        uint32_t off = 0;
        while (off < len) {
            DWORD got = 0;
            if (!ReadFile(pipe, p + off, len - off, &got, nullptr) || got == 0) return false;
            off += (uint32_t)got;
        }
        return true;
    }

    bool sendPacket(uint32_t opcode, const std::string& json) {
        if (m_pipe == INVALID_HANDLE_VALUE || opcode > 4 || json.size() > MAX_IPC_PAYLOAD) return false;
        uint32_t len = (uint32_t)json.size();
        if (!writeExact(m_pipe, &opcode, sizeof(opcode))) return false;
        if (!writeExact(m_pipe, &len, sizeof(len))) return false;
        if (len > 0 && !writeExact(m_pipe, json.data(), len)) return false;
        return true;
    }

    bool readPacket(uint32_t& opcode, std::string& payload) {
        if (m_pipe == INVALID_HANDLE_VALUE) return false;
        uint32_t len = 0;
        if (!readExact(m_pipe, &opcode, sizeof(opcode))) return false;
        if (!readExact(m_pipe, &len, sizeof(len))) return false;
#ifdef ZEBRA_RUST_HOST
        if (!zebra_rs_ipc_check_header(opcode, len)) {
            closePipe();
            return false;
        }
#else
        if (opcode > 4 || len > MAX_IPC_PAYLOAD) {
            closePipe();
            return false;
        }
#endif
        payload.resize(len);
        if (len > 0 && !readExact(m_pipe, &payload[0], len)) {
            payload.clear();
            closePipe();
            return false;
        }
#ifdef ZEBRA_RUST_HOST
        if (!zebra_rs_ipc_check_payload(opcode, len ? (const uint8_t*)payload.data() : nullptr, payload.size())) {
            payload.clear();
            closePipe();
            return false;
        }
#endif
        return true;
    }

    bool handshake() {
        std::string cid;
        {
            std::lock_guard<std::mutex> lock(m_mutex);
            cid = m_clientId;
        }
        std::string json = OBFA("{\"v\":1,\"client_id\":\"") + escapeJson(cid) + OBFA("\"}");
        if (!sendPacket(0, json)) return false;
        uint32_t op = 0;
        std::string resp;
        if (readPacket(op, resp)) {
            return resp.find(OBFA("\"evt\":\"READY\"")) != std::string::npos;
        }
        return false;
    }

    bool clearActivity() {
        if (m_pipe == INVALID_HANDLE_VALUE) return false;
        char nonce[32];
        sprintf_s(nonce, OBFA("%u"), (unsigned int)GetTickCount());
        DWORD pid = GetCurrentProcessId();
        std::string json = OBFA("{\"cmd\":\"SET_ACTIVITY\",\"args\":{\"pid\":") + std::to_string(pid) + OBFA(",\"activity\":null},\"nonce\":\"") + std::string(nonce) + OBFA("\"}");
        if (!sendPacket(1, json)) return false;
        uint32_t op = 0;
        std::string resp;
        readPacket(op, resp);
        return true;
    }

    bool sendActivity(const DiscordActivity& act) {
        char nonce[32];
        sprintf_s(nonce, OBFA("%u"), (unsigned int)GetTickCount());
        DWORD pid = GetCurrentProcessId();

        std::string cid;
        {
            std::lock_guard<std::mutex> lock(m_mutex);
            cid = m_clientId;
        }

        std::string json = OBFA("{");
        json += OBFA("\"cmd\":\"SET_ACTIVITY\",");
        json += OBFA("\"args\":{");
        json += OBFA("\"pid\":") + std::to_string(pid) + OBFA(",");
        json += OBFA("\"activity\":{");
        json += OBFA("\"name\":\"ZebraEax\",");
        json += OBFA("\"details\":\"") + escapeJson(act.details) + OBFA("\",");
        json += OBFA("\"state\":\"") + escapeJson(act.state) + OBFA("\",");
        if (act.startTimestamp > 0) {
            json += OBFA("\"timestamps\":{\"start\":") + std::to_string(act.startTimestamp) + OBFA("},");
        }
        json += OBFA("\"assets\":{");
        bool firstAsset = true;
        if (!act.largeImage.empty()) {
            json += OBFA("\"large_image\":\"") + escapeJson(act.largeImage) + OBFA("\"");
            firstAsset = false;
        }
        if (!act.largeText.empty()) {
            if (!firstAsset) json += OBFA(",");
            json += OBFA("\"large_text\":\"") + escapeJson(act.largeText) + OBFA("\"");
            firstAsset = false;
        }
        if (!act.smallImage.empty()) {
            if (!firstAsset) json += OBFA(",");
            json += OBFA("\"small_image\":\"") + escapeJson(act.smallImage) + OBFA("\"");
            firstAsset = false;
            if (!act.smallText.empty()) {
                json += OBFA(",\"small_text\":\"") + escapeJson(act.smallText) + OBFA("\"");
            }
        }
        json += OBFA("}");
        json += OBFA("}");
        json += OBFA("},");
        json += OBFA("\"nonce\":\"") + std::string(nonce) + OBFA("\"");
        json += OBFA("}");

        if (!sendPacket(1, json)) return false;
        uint32_t op = 0;
        std::string resp;
        readPacket(op, resp);
        return true;
    }

    void waitMs(DWORD ms) {
        if (m_wakeEvt) WaitForSingleObject(m_wakeEvt, ms);
        else Sleep(ms);
    }

    void workerThread() {
        while (m_running.load()) {
            if (m_reconnectPending.exchange(false)) {
                if (m_connected.load()) clearActivity();
                closePipe();
            }

            if (!m_enabled.load()) {
                if (m_connected.load()) {
                    clearActivity();
                    closePipe();
                }
                waitMs(2000);
                continue;
            }

            if (m_pipe == INVALID_HANDLE_VALUE) {
                m_pipe = connectPipe();
                if (m_pipe != INVALID_HANDLE_VALUE) {
                    if (handshake()) {
                        m_connected = true;
                        m_dirty = true;
                    } else {
                        closePipe();
                    }
                }
            }

            if (m_connected.load()) {
                if (m_dirty.load()) {
                    DiscordActivity actCopy;
                    {
                        std::lock_guard<std::mutex> lock(m_mutex);
                        actCopy = m_activity;
                        m_dirty = false;
                    }
                    if (!sendActivity(actCopy)) {
                        closePipe();
                    }
                }
                if (!m_running.load() || m_reconnectPending.load()) continue;
                if (m_connected.load() && m_dirty.load()) continue;
                waitMs(m_connected.load() ? 2000 : 2500);
            } else {
                waitMs(2500);
            }
        }
        closePipe();
    }
};

} // namespace discord
