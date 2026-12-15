import type { Dict } from '../../index';

export default {
  // Update method
  'updates.policy.label': 'วิธีอัปเดต',
  'updates.policy.auto': 'ติดตั้งอัตโนมัติ',
  'updates.policy.notify': 'แจ้งเตือนเท่านั้น',
  'updates.policy.off': 'ไม่ตรวจสอบ',
  'updates.policy.autoHelp':
    'โบรกเกอร์ตรวจสอบอัปเดต ดาวน์โหลดเวอร์ชันที่ลงนามแล้ว และติดตั้งเองเมื่อไม่มีคำขอของเอเจนต์รออยู่ โค้ดใหม่จะทำงานโดยไม่ต้องให้คุณยืนยัน เปิดใช้เฉพาะเมื่อคุณเชื่อถือช่องทางเผยแพร่',
  'updates.policy.notifyHelp':
    'ค่าเริ่มต้น โบรกเกอร์ตรวจสอบอัปเดตและแจ้งให้คุณทราบ แล้วคุณติดตั้งเวอร์ชันด้วยการคลิกเดียว อัปเดตที่จำเป็นก็แสดงให้เห็นเท่านั้น และจะไม่ถูกติดตั้งโดยไม่มีคุณ',
  'updates.policy.offHelp': 'โบรกเกอร์ไม่ค้นหาอัปเดต คุณตรวจสอบเองได้ด้วยปุ่ม “ตรวจสอบทันที”',

  // State line
  'updates.status.unchecked': 'ยังไม่เคยตรวจสอบ',
  'updates.status.upToDate': 'คุณใช้เวอร์ชันล่าสุดอยู่',
  'updates.status.upToDateChecked': 'คุณใช้เวอร์ชันล่าสุดอยู่ ตรวจสอบเมื่อ {date}',
  'updates.status.available': 'มีเวอร์ชัน {version} ให้ใช้งาน',
  'updates.status.availableChecked': 'มีเวอร์ชัน {version} ให้ใช้งาน ตรวจสอบเมื่อ {date}',
  'updates.status.availableForced': 'มีเวอร์ชัน {version} ให้ใช้งาน และจำเป็นต้องอัปเดต เพราะเวอร์ชันของคุณไม่ได้รับการสนับสนุนอีกต่อไป',
  'updates.status.applying': 'กำลังอัปเดตเป็นเวอร์ชัน {version} โบรกเกอร์จะเริ่มใหม่ และหน้าต่างจะขาดการเชื่อมต่อไม่กี่วินาที',
  'updates.status.error': 'ตรวจสอบอัปเดตไม่ได้',
  'updates.status.errorChecked': 'ตรวจสอบอัปเดตไม่ได้ ลองครั้งล่าสุดเมื่อ {date}',
  'updates.checking': 'กำลังตรวจสอบการอัปเดต…',
  'updates.downloading': 'กำลังดาวน์โหลดเวอร์ชัน {version} และตรวจสอบลายเซ็น…',

  // Result of the last update
  'updates.result.applied': '{date}: อัปเดตจากเวอร์ชัน {from} เป็น {to} แล้ว',
  'updates.result.rolledBack': '{date}: อัปเดตเป็นเวอร์ชัน {to} ไม่สำเร็จ จึงกู้คืนเวอร์ชัน {from} แล้ว',
  'updates.result.failed': '{date}: อัปเดตเป็นเวอร์ชัน {to} ไม่สำเร็จ',

  // Settings section
  'updates.currentVersion': 'เวอร์ชันที่ติดตั้ง',
  'updates.checkNow': 'ตรวจสอบทันที',
  'updates.updateNow': 'อัปเดตทันที',
  'updates.waitApprovals': 'ปุ่มจะใช้งานได้เมื่อคุณตอบคำขอของเอเจนต์แล้ว',
  'updates.consent.title': 'คลังรหัสผ่านจะถูกล็อก',
  'updates.consent.confirm': 'อัปเดตและล็อก',
  'updates.consent.text': 'ตอนนี้รหัสผ่านถูกเก็บไว้ในหน่วยความจำของโบรกเกอร์เท่านั้น หลังอัปเดต โบรกเกอร์จะเริ่มใหม่และลืมรหัสผ่าน เอเจนต์จึงใช้รายการไม่ได้จนกว่าคุณจะป้อนรหัสผ่านของคลังอีกครั้ง',

  // Banner on the home page
  'updates.banner.released': 'เวอร์ชัน {version} ออกแล้ว',
  'updates.banner.forced': 'จำเป็นต้องอัปเดต เพราะเวอร์ชันของคุณไม่ได้รับการสนับสนุนอีกต่อไป',
  'updates.banner.install': 'โบรกเกอร์จะไม่ติดตั้งเอง',
  'updates.banner.open': 'เปิดการตั้งค่า',
  'updates.banner.installNow': 'ติดตั้งอัปเดต',
  'updates.banner.installing': 'กำลังติดตั้ง…',
} satisfies Dict;
