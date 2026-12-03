---
source: https://developer.work.weixin.qq.com/document/path/101039
title: "概述"
---

目录

- [API设置](#api%E8%AE%BE%E7%BD%AE)
- [接收回调与被动回复](#%E6%8E%A5%E6%94%B6%E5%9B%9E%E8%B0%83%E4%B8%8E%E8%A2%AB%E5%8A%A8%E5%9B%9E%E5%A4%8D)
- [示例代码](#%E7%A4%BA%E4%BE%8B%E4%BB%A3%E7%A0%81)

## API设置

若智能机器人开启API模式，当用户跟智能机器人交互时，企业微信会向智能机器人API设置中的URL的回调地址推送相关消息跟事件。

> 配置URL时，需要[验证url有效性](#59137/%E9%AA%8C%E8%AF%81url%E6%9C%89%E6%95%88%E6%80%A7)。  
> 请妥善保管你的URL、Token、Encoding-AESKey，切勿轻易透露给他人。

## 接收回调与被动回复

当用户跟智能机器人交互时，企业微信会向智能机器人的回调URL上推送相关消息或者事件，开发者可根据接收的[消息](#57141)或者[事件](#59058)，[被动回复消息](#59068)。具体流程如下：

> 接收消息与被动回复消息都需加密，加密方式参考[回调和回复的加解密方案](#59137)。

## 示例代码

我们以python为例，提供了一份示例代码，以供开发者参考（包含python2与python3两个版本）：[点击下载](https://dldir1.qq.com/wework/wwopen/file/aibot_demo_python.tar.gz)。
