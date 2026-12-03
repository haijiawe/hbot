---
source: https://open.dingtalk.com/document/development/hidden-event-list.md
title: "回调事件列表"
section: "事件订阅"
---

# 回调事件列表

<br />

|   分类    |             回调事件             |         说明         |    支持的应用类型     |
|---------|------------------------------|--------------------|----------------|
| 通讯录事件   | user_add_org                 | 通讯录用户增加。           | 企业内部应用 第三方企业应用 |
| 通讯录事件   | user_modify_org              | 通讯录用户更改。           | 企业内部应用 第三方企业应用 |
| 通讯录事件   | user_leave_org               | 通讯录用户离职。           | 企业内部应用 第三方企业应用 |
| 通讯录事件   | user_active_org              | 加入企业后用户激活。         | 企业内部应用 第三方企业应用 |
| 通讯录事件   | org_admin_add                | 通讯录用户被设为管理员。       | 企业内部应用 第三方企业应用 |
| 通讯录事件   | org_admin_remove             | 通讯录用户被取消设置管理员。     | 企业内部应用 第三方企业应用 |
| 通讯录事件   | org_dept_create              | 通讯录企业部门创建。         | 企业内部应用 第三方企业应用 |
| 通讯录事件   | org_dept_modify              | 通讯录企业部门修改。         | 企业内部应用 第三方企业应用 |
| 通讯录事件   | org_dept_remove              | 通讯录企业部门删除。         | 企业内部应用 第三方企业应用 |
| 通讯录事件   | org_remove                   | 企业被解散。             | 企业内部应用 第三方企业应用 |
| 通讯录事件   | org_change                   | 企业信息发生变更。          | 企业内部应用 第三方企业应用 |
| 通讯录事件   | label_user_change            | 员工角色信息发生变更。        | 企业内部应用 第三方企业应用 |
| 通讯录事件   | label_conf_add               | 增加角色或者角色组。         | 企业内部应用 第三方企业应用 |
| 通讯录事件   | label_conf_del               | 删除角色或者角色组。         | 企业内部应用 第三方企业应用 |
| 通讯录事件   | label_conf_modify            | 修改角色或者角色组。         | 企业内部应用 第三方企业应用 |
| 家校通讯录事件 | edu_user_insert              | 人员身份新增。            | 企业内部应用         |
| 家校通讯录事件 | edu_user_update              | 人员身份更新。            | 企业内部应用         |
| 家校通讯录事件 | edu_user_delete              | 人员身份删除。            | 企业内部应用         |
| 家校通讯录事件 | edu_user_relation_insert     | 人员关系新增。            | 企业内部应用         |
| 家校通讯录事件 | edu_user_relation_update     | 人员关系更新。            | 企业内部应用         |
| 家校通讯录事件 | edu_user_relation_delete     | 人员关系删除。            | 企业内部应用         |
| 家校通讯录事件 | edu_dept_insert              | 部门节点新增。            | 企业内部应用         |
| 家校通讯录事件 | edu_dept_update              | 部门节点更新。            | 企业内部应用         |
| 家校通讯录事件 | edu_dept_delete              | 部门节点删除。            | 企业内部应用         |
| 审批事件    | bpms_task_change             | 审批任务开始，结束，转交。      | 企业内部应用 第三方企业应用 |
| 审批事件    | bpms_instance_change         | 审批实例开始，结束。         | 企业内部应用 第三方企业应用 |
| 群会话事件   | chat_add_member              | 群会话添加人员。           | 企业内部应用         |
| 群会话事件   | chat_remove_member           | 群会话删除人员。           | 企业内部应用         |
| 群会话事件   | chat_quit                    | 群会话用户主动退群。         | 企业内部应用         |
| 群会话事件   | chat_update_owner            | 群会话更换群主。           | 企业内部应用         |
| 群会话事件   | chat_update_title            | 群会话更换群名称。          | 企业内部应用         |
| 群会话事件   | chat_disband                 | 群会话解散群。            | 企业内部应用         |
| 签到事件    | check_in                     | 用户签到事件。            | 企业内部应用         |
| 考勤事件    | attendance_check_record      | 员工打卡事件。            | 企业内部应用         |
| 考勤事件    | attendance_schedule_change   | 员工排班变更事件。          | 企业内部应用         |
| 考勤事件    | attendance_overtime_duration | 员工加班事件。            | 企业内部应用         |
| 会议室事件   | meetingroom_book             | 会议室预定等事件，预定成功、取消等。 | 企业内部应用         |
| 会议室事件   | meetingroom_room_info        | 会议室创建、更新、删除等。      | 企业内部应用         |
