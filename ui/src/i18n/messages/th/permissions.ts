import type { Dict } from '../../index';

export default {
  'permissions.title': 'สิทธิ์',
  'permissions.intro':
    'นี่คือคำตอบที่คุณให้ไว้ด้วย “อนุญาตเสมอ” สำหรับเว็บไซต์ สิทธิ์หนึ่งรายการครอบคลุมเอเจนต์หนึ่งตัว รายการหนึ่งรายการ และที่อยู่หนึ่งที่ เมื่อเพิกถอนแล้ว โบรกเกอร์จะถามอีกครั้ง',
  'permissions.revoked': 'เพิกถอนสิทธิ์แล้ว: {agent}, รายการ “{item}” โบรกเกอร์จะถามอีกครั้งในครั้งหน้า',
  'permissions.revokedAll': 'เพิกถอนสิทธิ์ทั้งหมดแล้ว โบรกเกอร์จะถามเกี่ยวกับทุกรายการอีกครั้งในครั้งหน้า',
  'permissions.notInLog': 'ไม่พบในบันทึก',
  'permissions.revokeAll': 'เพิกถอนทั้งหมด',
  'permissions.empty.title': 'คุณยังไม่ได้อนุญาตสิ่งใดแบบ “เสมอ”',
  'permissions.empty.hint': 'เมื่อเอเจนต์ขอใช้รายการและคุณเลือก “อนุญาตเสมอ” สิทธิ์จะปรากฏที่นี่',
  'permissions.table.aria': 'สิทธิ์ “อนุญาตเสมอ”',
  'permissions.table.agent': 'เอเจนต์',
  'permissions.table.item': 'รายการ',
  'permissions.table.scope': 'ที่อยู่หรือการดำเนินการ',
  'permissions.table.given': 'ให้เมื่อ',
  'permissions.table.lastUsed': 'ใช้ล่าสุด',
  'permissions.table.actions': 'การดำเนินการ',
  'permissions.card.given': 'ให้เมื่อ: {date}',
  'permissions.card.lastUsed': 'ใช้ล่าสุด: {date}',
  'permissions.revoke': 'เพิกถอน',
  'permissions.revoking': 'กำลังเพิกถอน…',
  'permissions.revokeAria': 'เพิกถอน: {agent}, {item}',
  'permissions.dialog.title': 'เพิกถอนสิทธิ์ทั้งหมดหรือไม่',
  'permissions.dialog.body': 'โบรกเกอร์จะลืมคำตอบ “อนุญาตเสมอ” ทั้งหมด ({count}) เอเจนต์ต้องขออนุญาตคุณใหม่ทุกรายการ',
} satisfies Dict;
