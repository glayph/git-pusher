# GitPush Studio (Pure Rust)

একটি মিনিমালিস্টিক, দ্রুত এবং ফ্রস্টেড-গ্লাস লুকের ক্রস-প্ল্যাটফর্ম ডেস্কটপ অ্যাপ্লিকেশন যা **১০০% Rust (`eframe` / `egui`)** দিয়ে তৈরি। Windows, Linux ও macOS-এ কোনো JavaScript/Electron ছাড়াই সরাসরি নেটিভ GPU-অ্যাক্সিলারেটেড অ্যাপ হিসেবে চলে।

## মূল ফিচারসমূহ
- **১০০% Pure Rust:** দ্রুত স্টার্টআপ, কম RAM ব্যবহার (~20–30 MB), এবং `window-vibrancy` + কাস্টম ফ্রস্টেড-গ্লাস Dark/Light থিম।
- **নিরাপদ GitHub Token কানেকশন:** OS Keychain (`Windows Credential Manager` / `macOS Keychain` / `Linux libsecret`) এ এনক্রিপ্টেড অবস্থায় সংরক্ষিত হয়।
- **IDE-স্টাইল প্রজেক্ট এক্সপ্লোরার:** লোকাল ফোল্ডার, একক/একাধিক ফাইল অথবা `.zip` আর্কাইভ (স্মার্ট রুট ফ্ল্যাটেনিংসহ) লোড করে প্রিভিউ ও সিলেক্ট করার সুবিধা।
- **সিক্রেট ও বড় ফাইল স্ক্যানার:** পুশ করার আগে `.env`, প্রাইভেট কী, API টোকেন প্যাটার্ন এবং ১০০MB+ ফাইল ফ্ল্যাগ করে।
- **কাস্টমাইজেবল পুশ ও অ্যাডমিন কন্ট্রোল:** `Direct Push`, `New Branch + PR`, `--force-with-lease`, `--force`, `--amend`, ট্যাগ, রিলিজ এবং নতুন রিপোজিটরি তৈরি।
- **ড্রাই-রান ও লাইভ CLI লগ:** বটম ড্রয়ারে প্রতিটি `git` কমান্ডের লাইভ আউটপুট দেখা যায়।

## বিল্ড ও রান করার নিয়ম

### ১. পূর্বশর্ত
- Rust (`rustup` / `cargo` stable)
- `git` (PATH-এ ইনস্টল করা থাকতে হবে)

### ২. Linux সিস্টেম ডিপেন্ডেন্সি (শুধু Ubuntu/Debian এর জন্য)
```bash
sudo apt-get install -y libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libgtk-3-dev libsecret-1-dev libwayland-dev
```

### ৩. রান বা বিল্ড করুন
```bash
# ডেভেলপমেন্ট মোডে রান
cargo run

# প্রোডাকশন রিলিজ বাইনারি বিল্ড (দ্রুত ও ছোট সাইজ)
cargo build --release
```

### ৪. অটোমেটেড ক্রস-প্ল্যাটফর্ম বিল্ড (GitHub Actions)
এই প্রজেক্টে `.github/workflows/release.yml` যুক্ত করা আছে। রিপোজিটরিতে কোনো ট্যাগ (`v0.1.0`) পুশ করলেই GitHub স্বয়ংক্রিয়ভাবে **Windows (`.exe`)**, **Linux**, ও **macOS (Apple Silicon)** এর বাইনারি তৈরি করে দেবে।
