import type { Dict } from '../../index';

export default {
  'errors.noConnection': 'ไม่มีการเชื่อมต่อกับโบรกเกอร์บนคอมพิวเตอร์เครื่องนี้ โบรกเกอร์อาจหยุดทำงาน ปิดหน้าต่างแล้วเปิด “Vaultwarden MCP Broker” จากเมนูเริ่ม',
  'errors.timeout': 'โบรกเกอร์ไม่ตอบสนองในเวลาที่กำหนด ลองอีกครั้ง',
  'errors.unauthorized': 'ปิดหน้าต่างแล้วเปิด “Vaultwarden MCP Broker” จากเมนูเริ่ม',
  'errors.badToken':
    'ลิงก์ลงชื่อเข้าใช้หมดอายุแล้ว ลิงก์ใช้ได้ครึ่งนาทีและใช้ได้ครั้งเดียว ปิดหน้าต่างแล้วเปิด “Vaultwarden MCP Broker” จากเมนูเริ่ม',
  'errors.generic': 'ไม่สำเร็จ ลองอีกครั้ง หากยังเกิดข้อผิดพลาด ให้คัดลอกรายละเอียดสำหรับฝ่ายสนับสนุนด้านล่าง',
  'errors.form.serverRequired': 'ป้อนที่อยู่ของคลังรหัสผ่าน',
  'errors.form.serverInvalid': 'ที่อยู่ของเซิร์ฟเวอร์ไม่ถูกต้อง',
  'errors.form.serverHttps': 'ที่อยู่ของเซิร์ฟเวอร์ต้องขึ้นต้นด้วย https://',
  'errors.form.emailRequired': 'ป้อนอีเมลของคุณ',
  'errors.form.emailInvalid': 'ที่อยู่อีเมลไม่ถูกต้อง',
} satisfies Dict;
