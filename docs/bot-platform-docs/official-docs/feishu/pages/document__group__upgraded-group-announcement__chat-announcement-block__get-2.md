---
source: https://open.feishu.cn/document/group/upgraded-group-announcement/chat-announcement-block/get-2.md
title: "获取所有子块"
section: "群组"
---

# 获取所有子块

获取群公告中指定块的所有子块的富文本内容并分页返回。

**注意事项**：**应用频率限制**：单个应用调用频率上限为每秒 10 次，超过该频率限制，接口将返回 HTTP 状态码 400 及错误码 99991400。当请求被限频，应用需要处理限频状态码，并使用指数退避算法或其它一些频控策略降低对 API 的调用速率。

## 前提条件

- 应用需要开启[机器人能力](https://open.feishu.cn/document/uAjLw4CM/ugTN1YjL4UTN24CO1UjN/trouble-shooting/how-to-enable-bot-ability)。
- 调用当前接口的用户或者机器人必须在对应的群组内。
- 获取内部群信息时，调用当前接口的用户或者机器人必须与对应群组在同一租户下。

## 请求

基本 | &nbsp;
---|---
HTTP URL | https://open.feishu.cn/open-apis/docx/v1/chats/:chat_id/announcement/blocks/:block_id/children
HTTP Method | GET
支持的应用类型 | Custom App、Store App
权限要求<br>**调用该 API 所需的权限。开启其中任意一项权限即可调用** | 查看群公告信息(im:chat.announcement:read)
字段权限要求 | **注意事项**：该接口返回体中存在下列敏感字段，仅当开启对应的权限后才会返回；如果无需获取这些字段，则不建议申请<br>获取用户 user ID(contact:user.employee_id:readonly)

### 请求头

名称 | 类型 | 必填 | 描述
---|---|---|---
Authorization | string | 是 | `tenant_access_token`<br>或<br>`user_access_token`<br>**值格式**："Bearer `access_token`"<br>**示例值**："Bearer u-7f1bcd13fc57d46bac21793a18e560"<br>[了解更多：如何选择与获取 access token](https://open.feishu.cn/document/uAjLw4CM/ugTN1YjL4UTN24CO1UjN/trouble-shooting/how-to-choose-which-type-of-token-to-use)

### 路径参数

名称 | 类型 | 描述
---|---|---
chat_id | string | 群 ID。获取方式：<br>- [创建群](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/im-v1/chat/create)，从返回结果中获取该群的 chat_id。<br>- 调用[获取用户或机器人所在的群列表](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/im-v1/chat/list)接口，可以查询用户或机器人所在群的 chat_id。<br>- 调用[搜索对用户或机器人可见的群列表](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/im-v1/chat/search)，可搜索用户或机器人所在的群、对用户或机器人公开的群的 chat_id。<br>**注意**：单聊（群类型为 `p2p`）不支持获取群公告。<br>**示例值**："oc_5ad11d72b830411d72b836c20"
block_id | string | Block 的唯一标识。你可通过调用[获取群公告所有块](https://open.feishu.cn/document/ukTMukTMukTM/uUDN04SN0QjL1QDN/document-docx/docx-v1/chat-announcement-block/list)接口获取块的 block_id。<br>**示例值**："doxcnO6UW6wAw2qIcYf4hZpFIth"

### 查询参数

名称 | 类型 | 必填 | 描述
---|---|---|---
revision_id | int | 否 | 查询的群公告版本，-1 表示群公告最新版本。群公告创建后，版本为 1。若查询的版本为群公告最新版本，则需要持有群公告的阅读权限；若查询的版本为群公告的历史版本，则需要持有群公告的更新权限。<br>**示例值**：-1<br>**默认值**：`-1`<br>**数据校验规则**：<br>- 最小值：`-1`
page_token | string | 否 | 分页标记，第一次请求不填，表示从头开始遍历；分页查询结果还有更多项时会同时返回新的 page_token，下次遍历可采用该 page_token 获取查询结果<br>**示例值**："aw7DoMKBFMOGwqHCrcO8w6jCmMOvw6ILeADCvsKNw57Di8O5XGV3LG4_w5HCqhFxSnDCrCzCn0BgZcOYUg85EMOYcEAcwqYOw4ojw5QFwofCu8KoIMO3K8Ktw4IuNMOBBHNYw4bCgCV3U1zDu8K-J8KSR8Kgw7Y0fsKZdsKvW3d9w53DnkHDrcO5bDkYwrvDisOEPcOtVFJ-I03CnsOILMOoAmLDknd6dsKqG1bClAjDuS3CvcOTwo7Dg8OrwovDsRdqIcKxw5HDohTDtXN9w5rCkWo"
page_size | int | 否 | 分页大小<br>**示例值**：500<br>**默认值**：`500`<br>**数据校验规则**：<br>- 最小值：`1`
user_id_type | string | 否 | 用户 ID 类型<br>**示例值**："open_id"<br>**可选值有**：<br>- open_id：标识一个用户在某个应用中的身份。同一个用户在不同应用中的 Open ID 不同。[了解更多：如何获取 Open ID](https://open.feishu.cn/document/uAjLw4CM/ugTN1YjL4UTN24CO1UjN/trouble-shooting/how-to-obtain-openid)<br>- union_id：标识一个用户在某个应用开发商下的身份。同一用户在同一开发商下的应用中的 Union ID 是相同的，在不同开发商下的应用中的 Union ID 是不同的。通过 Union ID，应用开发商可以把同个用户在多个应用中的身份关联起来。[了解更多：如何获取 Union ID？](https://open.feishu.cn/document/uAjLw4CM/ugTN1YjL4UTN24CO1UjN/trouble-shooting/how-to-obtain-union-id)<br>- user_id：标识一个用户在某个租户内的身份。同一个用户在租户 A 和租户 B 内的 User ID 是不同的。在同一个租户内，一个用户的 User ID 在所有应用（包括商店应用）中都保持一致。User ID 主要用于在不同的应用间打通用户数据。[了解更多：如何获取 User ID？](https://open.feishu.cn/document/uAjLw4CM/ugTN1YjL4UTN24CO1UjN/trouble-shooting/how-to-obtain-user-id)<br>**默认值**：`open_id`<br>**当值为 `user_id`，字段权限要求**：<br>获取用户 user ID(contact:user.employee_id:readonly)

## 响应

### 响应体

名称 | 类型 | 描述
---|---|---
code | int | 错误码，非 0 表示失败
msg | string | 错误描述
data | \- | \-
items | block\[\] | Block 的 Children 列表
block_id | string | 子块的唯一标识
parent_id | string | 子块的父块 ID
children | string\[\] | 子块的子块 ID 列表
block_type | int | Block 类型<br>**可选值有**：<br>- 1：页面 Block<br>- 2：文本 Block<br>- 3：标题 1 Block<br>- 4：标题 2 Block<br>- 5：标题 3 Block<br>- 6：标题 4 Block<br>- 7：标题 5 Block<br>- 8：标题 6 Block<br>- 9：标题 7 Block<br>- 10：标题 8 Block<br>- 11：标题 9 Block<br>- 12：无序列表 Block<br>- 13：有序列表 Block<br>- 14：代码块 Block<br>- 15：引用 Block<br>- 17：待办事项 Block<br>- 18：多维表格 Block<br>- 19：高亮块 Block<br>- 20：会话卡片 Block<br>- 21：流程图 & UML Block<br>- 22：分割线 Block。为空结构体，需传入 `{}` 创建分割线 Block。<br>- 23：文件 Block<br>- 24：分栏 Block<br>- 25：分栏列 Block<br>- 26：内嵌网页 Block<br>- 27：图片 Block<br>- 28：开放平台小组件 Block<br>- 29：思维笔记 Block<br>- 30：电子表格 Block<br>- 31：表格 Block。了解如何在文档中插入表格，参考[文档常见问题-如何插入表格并往单元格填充内容](https://open.feishu.cn/document/ukTMukTMukTM/uUDN04SN0QjL1QDN/document-docx/docx-v1/faq)。<br>- 32：表格单元格 Block<br>- 33：视图 Block<br>- 34：引用容器 Block。为空结构体，需传入 `{}` 创建引用容器 Block。<br>- 35：任务 Block<br>- 36：OKR Block<br>- 37：OKR Objective Block<br>- 38：OKR Key Result Block<br>- 39：OKR 进展 Block<br>- 40：文档小组件 Block<br>- 41：Jira 问题 Block<br>- 42：Wiki 子目录 Block<br>- 43：画板 Block<br>- 44：议程 Block<br>- 45：议程项 Block<br>- 46：议程项标题 Block<br>- 47：议程项内容 Block<br>- 48：链接预览 Block<br>- 999：未支持 Block
page | text | 文档的根 Block，也称页面 Block
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
text | text | 文本 Block
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
heading1 | text | 一级标题 Block
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
heading2 | text | 二级标题 Block
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
heading3 | text | 三级标题 Block
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
heading4 | text | 四级标题 Block
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
heading5 | text | 五级标题 Block
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
heading6 | text | 六级标题 Block
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
heading7 | text | 七级标题 Block
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
heading8 | text | 八级标题 Block
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
heading9 | text | 九级标题 Block
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
bullet | text | 无序列表 Block
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
ordered | text | 有序列表 Block
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
code | text | 代码块 Block
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
quote | text | 引用 Block
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | text | 公式 Block
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
todo | text | 待办事项 Block
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
bitable | bitable | 多维表格 Block
token | string | 多维表格文档 Token
callout | callout | 高亮块 Block
background_color | int | 高亮块背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：中红色<br>- 9：中橙色<br>- 10：中黄色<br>- 11：中绿色<br>- 12：中蓝色<br>- 13：中紫色<br>- 14：灰色<br>- 15：浅灰色
border_color | int | 边框色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
text_color | int | 文字颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
emoji_id | string | 高亮块图标
chat_card | chat_card | 群聊卡片 Block
chat_id | string | 群聊天会话 ID。获取方式参考[群 ID 说明](ssl:ttdoc//uAjLw4CM/ukTMukTMukTM/reference/im-v1/chat-id-description)
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
diagram | diagram | 流程图/UML Block
diagram_type | int | 绘图类型<br>**可选值有**：<br>- 1：流程图<br>- 2：UML 图
divider | divider | 分割线 Block。为空结构体，需传入 `{}` 创建分割线 Block。
file | file | 文件 Block。了解如何在文档中插入文件，参考[文档常见问题-如何插入文件/附件](https://open.feishu.cn/document/ukTMukTMukTM/uUDN04SN0QjL1QDN/document-docx/docx-v1/faq)。
token | string | 附件 Token
name | string | 文件名
view_type | int | 视图类型，卡片视图（默认）或预览视图<br>**可选值有**：<br>- 1：卡片视图<br>- 2：预览视图
grid | grid | 分栏 Block
column_size | int | 分栏列数量
grid_column | grid_column | 分栏列 Block
width_ratio | int | 当前分栏列占整个分栏的比例，单位 %
iframe | iframe | 内嵌 Block
component | iframe_component | iframe 的组成元素
iframe_type | int | iframe 类型<br>**可选值有**：<br>- 1：哔哩哔哩<br>- 2：西瓜视频<br>- 3：优酷<br>- 4：Airtable<br>- 5：百度地图<br>- 6：高德地图<br>- 7：Undefined<br>- 8：Figma<br>- 9：墨刀<br>- 10：Canva<br>- 11：CodePen<br>- 12：飞书问卷<br>- 13：金数据<br>- 14：Undefined<br>- 15：Undefined<br>- 99：Other
url | string | iframe 目标 url（需要进行 url_encode）
image | image | 图片 Block。了解如何在文档中插入图片，参考[文档常见问题-如何插入图片](https://open.feishu.cn/document/ukTMukTMukTM/uUDN04SN0QjL1QDN/document-docx/docx-v1/faq)。
width | int | 宽度单位 px
height | int | 高度单位 px
token | string | 图片 Token
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
isv | isv | 三方 Block
component_id | string | 团队互动应用唯一ID。该 ID 可通过调用[创建 BlockEntity](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/block-v2/entity/create) 接口，并从响应体中的 block_id 中获取，创建时使用的 `block_type_id` 需要与 `component_type_id` 一致。
component_type_id | string | 团队互动应用类型，比如信息收集"blk_5f992038c64240015d280958"。该 ID 可在 [开发者后台](https://open.feishu.cn/app) > **应用详情页** > **应用能力** > **云文档小组件** > **BlockTypeID** 获取。
add_ons | add_ons | Add-ons
component_id | string | 文档小组件 ID。该 ID 可通过调用[创建 BlockEntity](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/block-v2/entity/create) 接口，并从响应体中的 block_id 中获取，创建时使用的 `block_type_id` 需要与 `component_type_id` 一致。
component_type_id | string | 文档小组件类型，比如问答互动"blk_636a0a6657db8001c8df5488"。该 ID 可在 [开发者后台](https://open.feishu.cn/app) > **应用详情页** > **应用能力** > **云文档小组件** > **BlockTypeID** 获取。
record | string | 文档小组件内容数据，JSON 字符串
mindnote | mindnote | 思维笔记 Block
token | string | 思维导图 token
sheet | sheet | 电子表格 Block
token | string | 电子表格 block 的 token 和工作表的 ID 的组合
table | table | 表格 Block
cells | string\[\] | 单元格数组，数组元素为 Table Cell Block 的 ID
property | table_property | 表格属性
row_size | int | 行数<br>- **创建块**接口中，该字段最大值为 9 <br>- **创建嵌套块**接口中，在单个表格单元格不超过上限 2000 情况下，该字段无固定最大值
column_size | int | 列数<br>- **创建块**接口中，该字段最大值为 9 <br>- **创建嵌套块**接口中，该字段最大值为 100
column_width | int\[\] | 列宽，单位像素（px）
merge_info | table_merge_info\[\] | 单元格合并信息。创建 Table 时，此属性只读，将由系统自动生成。如果需要合并单元格，可以通过更新块接口的子请求 `merge_table_cells` 实现
row_span | int | 从当前行索引起被合并的连续行数
col_span | int | 从当前列索引起被合并的连续列数
header_row | boolean | 设置首行为标题行
header_column | boolean | 设置首列为标题列
table_cell | table_cell | 单元格 Block
view | view | 视图 Block
view_type | int | 视图类型<br>**可选值有**：<br>- 1：卡片视图<br>- 2：预览视图<br>- 3：内联视图
undefined | undefined | 未支持 Block
quote_container | quote_container | 引用容器 Block。为空结构体，需传入 `{}` 创建引用容器 Block。
task | task | 任务 Block
task_id | string | 任务 ID，查询具体任务详情见 [获取任务详情](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/task-v2/task/get)
folded | boolean | 折叠状态
okr | okr | OKR Block，仅可在使用 `user_access_token` 时创建
okr_id | string | OKR ID，获取需要插入的 OKR ID 可见[获取用户的 OKR 列表](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/okr-v1/user-okr/list)
period_display_status | string | 周期的状态<br>**可选值有**：<br>- default：默认<br>- normal：正常<br>- invalid：失效<br>- hidden：隐藏
period_name_zh | string | 周期名 - 中文
period_name_en | string | 周期名 - 英文
user_id | string | OKR 所属的用户 ID
visible_setting | okr_visible_setting | 可见性设置
progress_fill_area_visible | boolean | 进展编辑区域是否可见
progress_status_visible | boolean | 进展状态是否可见
score_visible | boolean | 分数是否可见
okr_objective | okr_objective | OKR Objective Block
objective_id | string | Objective ID
confidential | boolean | 是否在 OKR 平台设置了私密权限
position | int | Objective 的位置编号，对应 Block 中 O1、O2 的 1、2
score | int | 打分信息
visible | boolean | OKR Block 中是否展示该 Objective
weight | float | Objective 的权重
progress_rate | okr_progress_rate | 进展信息
mode | string | 状态模式<br>**可选值有**：<br>- simple：简单模式<br>- advanced：高级模式
current | float | 当前进度，单位 %，advanced 模式使用
percent | float | 当前进度百分比，simple 模式使用
progress_status | string | 进展状态<br>**可选值有**：<br>- unset：未设置<br>- normal：正常<br>- risk：有风险<br>- extended：已延期
start | float | 进度起始值，单位 %，advanced 模式使用
status_type | string | 状态计算类型<br>**可选值有**：<br>- default：以风险最高的 Key Result 状态展示<br>- custom：自定义
target | float | 进度目标值，单位 %，advanced 模式使用
content | text | Objective 的文本内容
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
okr_key_result | okr_key_result | OKR Key Result
kr_id | string | Key Result 的 ID
confidential | boolean | 是否在 OKR 平台设置了私密权限
position | int | Key Result 的位置编号，对应 Block 中 KR1、KR2 的 1、2。
score | int | 打分信息
visible | boolean | OKR Block 中此 Key Result 是否可见
weight | float | Key Result 的权重
progress_rate | okr_progress_rate | 进展信息
mode | string | 状态模式<br>**可选值有**：<br>- simple：简单模式<br>- advanced：高级模式
current | float | 当前进度，单位 %，advanced 模式使用
percent | float | 当前进度百分比，simple 模式使用
progress_status | string | 进展状态<br>**可选值有**：<br>- unset：未设置<br>- normal：正常<br>- risk：有风险<br>- extended：已延期
start | float | 进度起始值，单位 %，advanced 模式使用
status_type | string | 状态计算类型<br>**可选值有**：<br>- default：以风险最高的 Key Result 状态展示<br>- custom：自定义
target | float | 进度目标值，单位 %，advanced 模式使用
content | text | Key Result 的文本内容
style | text_style | 文本样式
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
done | boolean | todo 的完成状态。支持对 Todo 块进行修改
folded | boolean | 文本的折叠状态。支持对 Heading1~9、和有子块的 Text、Ordered、Bullet 和 Todo 块进行修改
language | int | 代码块的语言类型。仅支持对 Code 块进行修改<br>**可选值有**：<br>- 1：PlainText<br>- 2：ABAP<br>- 3：Ada<br>- 4：Apache<br>- 5：Apex<br>- 6：Assembly Language<br>- 7：Bash<br>- 8：CSharp<br>- 9：C++<br>- 10：C<br>- 11：COBOL<br>- 12：CSS<br>- 13：CoffeeScript<br>- 14：D<br>- 15：Dart<br>- 16：Delphi<br>- 17：Django<br>- 18：Dockerfile<br>- 19：Erlang<br>- 20：Fortran<br>- 21：FoxPro<br>- 22：Go<br>- 23：Groovy<br>- 24：HTML<br>- 25：HTMLBars<br>- 26：HTTP<br>- 27：Haskell<br>- 28：JSON<br>- 29：Java<br>- 30：JavaScript<br>- 31：Julia<br>- 32：Kotlin<br>- 33：LateX<br>- 34：Lisp<br>- 35：Logo<br>- 36：Lua<br>- 37：MATLAB<br>- 38：Makefile<br>- 39：Markdown<br>- 40：Nginx<br>- 41：Objective-C<br>- 42：OpenEdgeABL<br>- 43：PHP<br>- 44：Perl<br>- 45：PostScript<br>- 46：Power Shell<br>- 47：Prolog<br>- 48：ProtoBuf<br>- 49：Python<br>- 50：R<br>- 51：RPG<br>- 52：Ruby<br>- 53：Rust<br>- 54：SAS<br>- 55：SCSS<br>- 56：SQL<br>- 57：Scala<br>- 58：Scheme<br>- 59：Scratch<br>- 60：Shell<br>- 61：Swift<br>- 62：Thrift<br>- 63：TypeScript<br>- 64：VBScript<br>- 65：Visual Basic<br>- 66：XML<br>- 67：YAML<br>- 68：CMake<br>- 69：Diff<br>- 70：Gherkin<br>- 71：GraphQL<br>- 72：OpenGL Shading Language<br>- 73：Properties<br>- 74：Solidity<br>- 75：TOML
wrap | boolean | 代码块是否自动换行。支持对 Code 块进行修改
background_color | string | 块的背景色<br>**可选值有**：<br>- LightGrayBackground：浅灰色<br>- LightRedBackground：浅红色<br>- LightOrangeBackground：浅橙色<br>- LightYellowBackground：浅黄色<br>- LightGreenBackground：浅绿色<br>- LightBlueBackground：浅蓝色<br>- LightPurpleBackground：浅紫色<br>- PaleGrayBackground：中灰色<br>- DarkGrayBackground：灰色<br>- DarkRedBackground：中红色<br>- DarkOrangeBackground：中橙色<br>- DarkYellowBackground：中黄色<br>- DarkGreenBackground：中绿色<br>- DarkBlueBackground：中蓝色<br>- DarkPurpleBackground：中紫色
indentation_level | string | 首行缩进级别。仅支持对 Text 块进行修改。<br>**可选值有**：<br>- NoIndent：无缩进<br>- OneLevelIndent：一级缩进
sequence | string | 用于确定有序列表项编号，为具体数值或'auto'<br>- 开始新列表时，有序列表编号从 1 开始，sequence='1'<br>- 手动修改为非连续编号时，有序列表编号为设定的具体数值，如 sequence='3'<br>- 继续编号时，有序列表编号自动连续，sequence='auto'<br>- 部分历史数据和通过 OpenAPI 创建的有序列表不返回此字段
elements | text_element\[\] | 文本元素
text_run | text_run | 文字。支持对 Page、Text、Heading1~9、Bullet、Ordered、Code、Quote、Todo 块进行修改
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改。
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒。支持对 Text、Heading1~9、Bullet、Ordered、Quote、Todo 块进行修改
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联文件。仅支持删除或移动位置，不支持创建新的内联文件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联块。仅支持删除或移动位置，不支持创建新的内联块
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
okr_progress | okr_progress | OKR 进展信息
comment_ids | string\[\] | 评论 id 列表
jira_issue | jira_issue | Jira 问题
id | string | Jira 问题 ID
key | string | Jira 问题 key
wiki_catalog | wiki_catalog | Wiki 子目录 Block
wiki_token | string | 知识库 token
board | board | 画板 Block
token | string | 画板 token
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
width | int | 宽度，单位 px；不填时自动适应文档宽度；值超出文档最大宽度时，页面渲染为文档最大宽度
height | int | 高度，单位 px；不填时自动根据画板内容计算；值超出屏幕两倍高度时，页面渲染为屏幕两倍高度
agenda | agenda | 议程 Block
agenda_item | agenda_item | 议程项 Block
agenda_item_title | agenda_item_title | 议程项标题 Block
elements | agenda_title_element\[\] | 文本元素
text_run | text_run | 文字
content | string | 文本内容。要实现文本内容的换行，你可以：<br>- 在传入的文本内容中添加 `\n` 实现软换行（Soft Break，与在文档中通过操作 `Shift + Enter` 的效果一致）<br>- 创建一个新的文本 Block，实现两个文本 Block 之间的硬换行（Hard Break，与在文档中通过操作 `Enter` 的效果一致）<br>**注意**：软换行在渲染时可能会被忽略，具体取决于渲染器如何处理；硬换行在渲染时始终会显示为一个新行。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_user | mention_user | @用户
user_id | string | 用户 OpenID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
mention_doc | mention_doc | @文档
token | string | 云文档 token。获取方式参考[如何获取云文档资源相关 token（id）](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#08bb5df6)
obj_type | int | 云文档类型<br>**可选值有**：<br>- 1：Doc<br>- 3：Sheet<br>- 8：Bitable<br>- 11：MindNote<br>- 12：File<br>- 15：Slide<br>- 16：Wiki<br>- 22：Docx
url | string | 云文档链接（需要 url_encode)
title | string | 文档标题，只读属性
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
reminder | reminder | 日期提醒
create_user_id | string | 创建者用户 ID，ID 类型与查询参数 `user_id_type` 的取值一致。获取方式参考 `user_id_type` 参数说明。
is_notify | boolean | 是否通知
is_whole_day | boolean | 是日期还是整点小时
expire_time | string | 事件发生的时间（毫秒级时间戳）
notify_time | string | 触发通知的时间（毫秒级时间戳）
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
file | inline_file | 内联附件
file_token | string | 附件 token
source_block_id | string | 当前文档中该文件所处的 block 的 ID
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
undefined | undefined_element | 未支持的 TextElement
inline_block | inline_block | 内联 block
block_id | string | 关联的内联状态的 block 的 block_id
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
equation | equation | 公式
content | string | 符合 KaTeX 语法的公式内容，语法规则请参考：https://katex.org/docs/supported.html
text_element_style | text_element_style | 文本局部样式
bold | boolean | 加粗
italic | boolean | 斜体
strikethrough | boolean | 删除线
underline | boolean | 下划线
inline_code | boolean | inline 代码
background_color | int | 背景色<br>**可选值有**：<br>- 1：浅红色<br>- 2：浅橙色<br>- 3：浅黄色<br>- 4：浅绿色<br>- 5：浅蓝色<br>- 6：浅紫色<br>- 7：中灰色<br>- 8：红色<br>- 9：橙色<br>- 10：黄色<br>- 11：绿色<br>- 12：蓝色<br>- 13：紫色<br>- 14：灰色<br>- 15：浅灰色
text_color | int | 字体颜色<br>**可选值有**：<br>- 1：红色<br>- 2：橙色<br>- 3：黄色<br>- 4：绿色<br>- 5：蓝色<br>- 6：紫色<br>- 7：灰色
link | link | 链接
url | string | 超链接指向的 url (需要 url_encode)
comment_ids | string\[\] | 评论 ID 列表。在创建 Block 时，不支持传入评论 ID；在更新文本 Block 的 Element 时，允许将对应版本已存在的评论 ID 移动到同一个 Block 内的任意 Element 中，但不支持传入新的评论 ID。如需查询评论内容请阅览「[获取回复](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/drive-v1/file-comment-reply/list)」 API。
align | int | 对齐方式<br>**可选值有**：<br>- 1：居左排版<br>- 2：居中排版<br>- 3：居右排版
agenda_item_content | agenda_item_content | 议程项内容 Block
link_preview | link_preview | 链接预览 Block
url_type | string | 链接类型<br>**可选值有**：<br>- MessageLink：消息链接<br>- Undefined：未定义的链接类型
page_token | string | 下一个分页的分页标记
has_more | boolean | 是否还有下一个分页

### 响应体示例
```json
{
  "code": 0,
  "data": {
    "has_more": false,
    "items": [
      {
        "block_id": "EJ8pdBT6RoA2BtxKXfuc1TD0n8f",
        "block_type": 3,
        "heading1": {
          "elements": [
            {
              "text_run": {
                "content": "新版群公告",
                "text_element_style": {
                  "bold": false,
                  "inline_code": false,
                  "italic": false,
                  "strikethrough": false,
                  "underline": false
                }
              }
            }
          ],
          "style": {
            "align": 1,
            "folded": false
          }
        },
        "parent_id": "oc_5ad11d72b830411d72b836c20"
      },
      {
        "block_id": "WoF4dolv0ohvegxctR9c1t0sn4b",
        "block_type": 2,
        "parent_id": "oc_5ad11d72b830411d72b836c20",
        "text": {
          "elements": [
            {
              "text_run": {
                "content": "当你需要向群内所有成员传达",
                "text_element_style": {
                  "bold": false,
                  "inline_code": false,
                  "italic": false,
                  "strikethrough": false,
                  "underline": false
                }
              }
            },
            {
              "text_run": {
                "content": "重要信息",
                "text_element_style": {
                  "bold": true,
                  "inline_code": false,
                  "italic": false,
                  "strikethrough": false,
                  "underline": false
                }
              }
            },
            {
              "text_run": {
                "content": "时，可以使用群公告功能。后续入群的成员也可看到当前群公告。",
                "text_element_style": {
                  "bold": false,
                  "inline_code": false,
                  "italic": false,
                  "strikethrough": false,
                  "underline": false
                }
              }
            }
          ],
          "style": {
            "align": 1,
            "folded": false
          }
        }
      },
      {
        "block_id": "UPD7dhkrLo8ZCfxoAYLcuEbDnzd",
        "block_type": 2,
        "parent_id": "oc_5ad11d72b830411d72b836c20",
        "text": {
          "elements": [
            {
              "text_run": {
                "content": "群公告编辑",
                "text_element_style": {
                  "bold": false,
                  "inline_code": false,
                  "italic": false,
                  "strikethrough": false,
                  "underline": false
                }
              }
            },
            {
              "text_run": {
                "content": "支持实时保存及多人协作",
                "text_element_style": {
                  "background_color": 4,
                  "bold": false,
                  "inline_code": false,
                  "italic": false,
                  "strikethrough": false,
                  "underline": false
                }
              }
            },
            {
              "text_run": {
                "content": "，群成员",
                "text_element_style": {
                  "bold": false,
                  "inline_code": false,
                  "italic": false,
                  "strikethrough": false,
                  "underline": false
                }
              }
            },
            {
              "text_run": {
                "content": "可实时查看最新群公告内容。",
                "text_element_style": {
                  "background_color": 4,
                  "bold": false,
                  "inline_code": false,
                  "italic": false,
                  "strikethrough": false,
                  "underline": false
                }
              }
            }
          ],
          "style": {
            "align": 1,
            "folded": false
          }
        }
      }
    ]
  },
  "msg": "success"
}
```

### 错误码

HTTP状态码 | 错误码 | 描述 | 排查建议
---|---|---|---
400 | 1770001 | invalid param | 确认传入的参数是否合法
404 | 1770002 | not found | **文档场景中**：<br>文档的 `document_id` 不存在。请确认文档是否已被删除或 `document_id` 是否填写正确。参考[文档概述](https://open.feishu.cn/document/ukTMukTMukTM/uUDN04SN0QjL1QDN/document-docx/docx-overview)了解如何获取文档的 `document_id`。<br>**群公告场景中**：<br>群 ID `chat_id` 不存在。请确认群是否被解散或 `chat_id` 是否填写正确。
400 | 1772001 | Chat announcement can NOT be found in chat information. | 群公告信息异常。请重试，若仍无法解决请咨询[技术支持](https://applink.feishu.cn/TLJpeNdW)。
400 | 1772002 | Operator and chat can NOT be in different tenants. | 操作内部群时，操作者和被操作的群组必须在同一租户下。请检查当前调用身份是否和群组属于同一租户。
400 | 1772003 | Operator can NOT be out of the chat. | 操作者不在群组中。你需要将当前调用 API 的应用或用户[加入待操作的群组](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/im-v1/chat-members/create)后重试。
400 | 1772004 | The operator or invited bots does NOT have the authority to manage external chats without the scope. | 当前被操作的群为外部群，暂不支持操作外部群。
400 | 1772025 | Bot ability is not activated. | 应用未启用机器人能力。你需要登录[开发者后台](https://open.feishu.cn/app)，在应用详情页的 **应用能力** > **添加应用能力** 页面内，添加 **机器人** 能力，并发布应用使配置生效。具体操作参见[机器人能力](https://open.feishu.cn/document/uAjLw4CM/ugTN1YjL4UTN24CO1UjN/trouble-shooting/how-to-enable-bot-ability)。
400 | 1772006 | announcement type is not supported | 除「获取群公告基本信息」接口，其它新版群公告接口均无法操作 doc 类型的群公告，如需操作 doc 类型群公告请参考「[旧版群公告](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/im-v1/chat/chat-announcement/intro)」接口。
400 | 1772034 | The app is unavailable or inactivated by the tenant. | 应用在本租户下未安装或未启用。需要先安装应用，再使用应用调用接口。
403 | 1770032 | forbidden | **文档场景中**：<br>确认当前调用身份是否有文档阅读（获取相关接口）或编辑（更新、删除、创建相关接口）权限。请参考以下方式解决：<br>- 如果你使用的是 `tenant_access_token`，意味着当前应用没有文档权限。你需通过云文档网页页面右上方 **「...」** -> **「...更多」** ->**「添加文档应用」** 入口为应用添加文档权限。<br>**说明**：在 **添加文档应用** 前，你需确保目标应用至少开通了一个云文档或多维表格的 [API 权限](https://open.feishu.cn/document/ukTMukTMukTM/uYTM5UjL2ETO14iNxkTN/scope-list)。否则你将无法在文档应用窗口搜索到目标应用。<br>![](//sf3-cn.feishucdn.com/obj/open-platform-opendoc/22c027f63c540592d3ca8f41d48bb107_CSas7OYJBR.png?height=1994&maxWidth=550&width=3278)<br>- 如果你使用的是 `user_access_token`，意味着当前用户没有文档权限。你需通过云文档网页页面右上方 **分享** 入口为当前用户添加文档权限。<br>![image.png](//sf3-cn.feishucdn.com/obj/open-platform-opendoc/3e052d3bac56f9441296ae22e2969d63_a2DEYrJup8.png?height=278&maxWidth=550&width=1383)<br>了解具体操作步骤或其它添加权限方式，参考[云文档常见问题 3](https://open.feishu.cn/document/ukTMukTMukTM/uczNzUjL3czM14yN3MTN#16c6475a)。<br>对于创建和更新相关接口，你还需要确认：<br>- 当前调用身份是否有 MentionDoc 即 @文档 中文档的阅读权限<br>- MentionUser 即 @用户 中的用户是否在职且与当前调用身份互为联系人<br>- 当前调用身份是否具有群卡片的查看和分享权限<br>- 当前调用身份是否具有访问指定 Wiki 即知识库子目录的权限<br>- 当前调用身份是否具有 OKR、ISV、Add-Ons 等文档块的查看权限<br>**群公告场景中**：<br>当前的操作者没有群公告的编辑权限。解决方案：<br>- 方案一：调用[指定群管理员](https://open.feishu.cn/document/uAjLw4CM/ukTMukTMukTM/reference/im-v1/chat-managers/add_managers)接口，将当前操作者置为群管理员，然后重试。<br>- 方案二：在 **飞书客户端 > 群组 > 设置 > 群管理** 中，将 **谁可以编辑群信息** 设置为 **所有群成员**，然后重试。<br>对于创建和更新相关接口，你还需要确认：<br>- 当前调用身份是否有 MentionDoc 即 @文档 中文档的阅读权限<br>- MentionUser 即 @用户 中的用户是否在职且与当前调用身份互为联系人<br>- 当前调用身份是否具有群卡片的查看和分享权限<br>- 当前调用身份是否具有访问指定 Wiki 即知识库子目录的权限<br>- 当前调用身份是否具有 OKR、ISV、Add-Ons 等文档块的查看权限
500 | 1771001 | server internal error | 服务器内部错误。请重试，若仍无法解决请咨询[技术支持](https://applink.feishu.cn/TLJpeNdW)。
500 | 1771002 | gateway server internal error | 网关服务内部错误。请重试，若仍无法解决请咨询[技术支持](https://applink.feishu.cn/TLJpeNdW)。
500 | 1771003 | gateway marshal error | 网关服务解析错误。请重试，若仍无法解决请咨询[技术支持](https://applink.feishu.cn/TLJpeNdW)。
500 | 1771004 | gateway unmarshal error | 网关服务反解析错误。请重试，若仍无法解决请咨询[技术支持](https://applink.feishu.cn/TLJpeNdW)。
503 | 1771005 | system under maintenance | 系统服务正在维护中，请重试，若仍无法解决请咨询[技术支持](https://applink.feishu.cn/TLJpeNdW)
