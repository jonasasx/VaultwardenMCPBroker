import type { Dict } from '../../index';

export default {
  'common.close': 'ปิด',
  'common.cancel': 'ยกเลิก',
  'common.retry': 'ลองอีกครั้ง',
  'common.loading': 'กำลังโหลด…',
  'common.expertTitle': 'สำหรับผู้ใช้ขั้นสูง',
  'common.password.show': 'แสดงรหัสผ่าน',
  'common.password.hide': 'ซ่อนรหัสผ่าน',
  'common.support.copy': 'คัดลอกรายละเอียดสำหรับฝ่ายสนับสนุน',
  'common.support.copied': 'คัดลอกรายละเอียดแล้ว',
  'common.support.copyFailed': 'คัดลอกไม่สำเร็จ แจ้งผู้ดูแลระบบว่า “{code}”',
  'common.risk.askOnFirstUse.title': 'ปิดการถามเมื่อใช้รายการครั้งแรกหรือไม่',
  'common.risk.askOnFirstUse.text':
    'ตอนนี้เอเจนต์ใช้รายการไม่ได้จนกว่าคุณจะอนุญาต หากปิดการถาม เอเจนต์ทุกตัวบนคอมพิวเตอร์เครื่องนี้จะใช้รายการใดก็ได้จากคลังรหัสผ่านโดยที่คุณไม่รู้ ปิดเฉพาะเมื่อคุณไว้ใจเอเจนต์ทุกตัวที่ทำงานอยู่ที่นี่',
  'common.risk.askOnFirstUse.confirm': 'ปิดต่อไป',
  'common.risk.bindHost.title': 'ปิดการผูกกับที่อยู่ของรายการหรือไม่',
  'common.risk.bindHost.text':
    'ตอนนี้โบรกเกอร์ส่งรหัสผ่านให้คำขอผ่านเครือข่ายเฉพาะเว็บไซต์ที่ระบุไว้ในรายการ หากปิดการผูก เอเจนต์จะส่งรหัสผ่านจากรายการไปยังที่อยู่ใดก็ได้ รวมถึงที่อยู่ที่ไม่ใช่ของคุณ ปิดเฉพาะเมื่อคุณเข้าใจว่าต้องปิดเพราะอะไร',
  'common.risk.bindHost.confirm': 'ปิดต่อไป',
  'common.risk.explain': 'เพื่อยืนยันว่าเป็นคุณ ให้ป้อนรหัสที่แสดงด้านล่าง รหัสมีอายุ 2 นาที',
  'common.risk.stale': 'รหัสก่อนหน้าหมดอายุหรือป้อนไม่ถูกต้อง จึงแสดงรหัสใหม่',
  'common.risk.codeLabel': 'รหัสยืนยัน',
  'common.risk.enterCode': 'ป้อนรหัส',
  'common.risk.keep': 'เปิดไว้ต่อไป',
} satisfies Dict;
