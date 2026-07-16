# DiskMOR - Disk Usage Monitor

แอปพลิเคชัน GUI สำหรับตรวจสอบการใช้งานพื้นที่ดิสก์ เขียนด้วย Rust

## Features

### 📊 Disk Overview
- แสดงข้อมูลการใช้งานดิสก์ทั้งหมดในระบบ
- Progress bar แสดงเปอร์เซ็นต์การใช้งานพร้อมสีที่เปลี่ยนตามระดับ
  - สีน้ำเงิน: < 75%
  - สีส้ม: 75-90%
  - สีแดง: ≥ 90%
- แสดงข้อมูล: ชื่อดิสก์, mount point, filesystem, พื้นที่ทั้งหมด/ใช้แล้ว/ว่าง
- รีเฟรชอัตโนมัติทุก 5 วินาที

### 📁 Folder Browser

#### 🚀 Dual Scan Modes
1. **⚡ Quick Scan (แนะนำ)**
   - สแกนเร็วมาก
   - แสดงขนาดโฟลเดอร์แบบประมาณการ (~)
   - เหมาะสำหรับดูภาพรวม

2. **🔍 Deep Scan**
   - คำนวณขนาดที่แม่นยำ 100%
   - ใช้ parallel processing + caching
   - เร็วกว่าเดิม 3-5 เท่า
   - สแกนทุกไฟล์ในโฟลเดอร์ย่อย

#### Navigation
- **Browse folders** - คลิกปุ่ม "Browse Folders" เพื่อเข้าดูโฟลเดอร์ในดิสก์
- **แสดงขนาดแต่ละโฟลเดอร์** - เรียงจากใหญ่ไปเล็ก
- **Navigation Buttons:**
  - คลิกที่โฟลเดอร์เพื่อเข้าไปดูข้างใน
  - ⬆️ **Parent Folder** - กลับไปโฟลเดอร์ระดับบน
  - ⬅️ **Back to Disks** - กลับไปหน้าแสดงดิสก์ทั้งหมด
- **แสดง path ปัจจุบัน** - เห็นว่าอยู่ที่โฟลเดอร์ไหน
- แสดงทั้งโฟลเดอร์ (📁) และไฟล์ (📄)

### ⚡ Performance Optimizations
- **Async Scanning** - UI ไม่ค้างขณะสแกน
- **Parallel Processing** - ใช้ทุก CPU core
- **Smart Caching** - cache ขนาดไฟล์ที่คำนวณแล้ว
- **jwalk** - parallel directory traversal
- **rayon** - data parallelism
- **DashMap** - concurrent hashmap สำหรับ cache

## Requirements

- Rust (1.70+)
- Cargo

## Installation & Build

```bash
cd DiskMOR
cargo build --release
```

## Run

```bash
cargo run --release
```

หรือรันไฟล์ executable ที่ build เสร็จแล้ว:
- Windows: `target/release/DiskMOR.exe`
- Linux/Mac: `target/release/DiskMOR`

## Dependencies

- **eframe**: GUI framework
- **egui**: UI toolkit
- **sysinfo**: อ่านข้อมูลระบบและดิสก์
- **thousands**: จัดรูปแบบตัวเลข
- **poll-promise**: async operations
- **rayon**: parallel processing
- **jwalk**: parallel directory walking
- **dashmap**: concurrent hashmap
- **num_cpus**: detect CPU cores

## Tips

1. **Quick Scan** - ใช้สำหรับการดูภาพรวมเร็วๆ
2. **Deep Scan** - ใช้เมื่อต้องการความแม่นยำ 100%
3. สามารถสลับ scan mode ได้ตลอดเวลา
4. Deep scan จะเร็วขึ้นเรื่อยๆ เมื่อมีการ cache มากขึ้น

## License

MIT License
