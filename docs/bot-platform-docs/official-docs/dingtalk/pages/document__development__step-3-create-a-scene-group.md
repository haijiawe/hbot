---
source: https://open.dingtalk.com/document/development/step-3-create-a-scene-group.md
title: "存量群升级为场景群"
section: "服务端 API"
---

# 存量群升级为场景群

如果你需要将存量群升级为场景群，可以参考本文档操作步骤。  

## **前提条件**

完成[创建群聊会话（场景群）](https://open.dingtalk.com/document/development/create-a-group-chat-session.md)的流程。

## **操作步骤**

1. 登录[开发者后台](https://open-dev.dingtalk.com/#/)，单击顶部导航栏**开放能力** \> **场景群。**选择侧边导航栏**群模板。**

2. 选择目标群模板，单击目标群模板右下角**灰度，** 填写[企业CorpId](https://open.dingtalk.com/document/dingstart/basic-concepts-beta#91c2ae57b23p9.md)。

3. 存量群升级场景群：

   * 调用[启用群模板](https://open.dingtalk.com/document/development/enable-a-group-template.md)接口，你可以将存量群升级为场景群。

   * 你可以登录钉钉客户端：

     1. 找到目标群会话，单击右上角群设置标识。

     2. 单击**群管理** \> **快捷栏管理** \> **管理酷应用**，进入酷应用页面。

     3. 单击最下方**群模板设置**，选择上述目标群模板开启即可。

        ![image](https://help-static-aliyun-doc.aliyuncs.com/assets/img/zh-CN/1820719071/p771006.png)

> 如果你需要通过接口直接创建场景群，请参考 [创建场景群](https://open.dingtalk.com/document/development/create-a-scene-group.md)接口。
