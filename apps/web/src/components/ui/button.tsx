/**
 * 共享按钮原语。
 *
 * 只统一“变体 / 尺寸 / 类型”三件事，视觉仍由 `bd-btn` 系列类承担；这样旧页面
 * 可以逐个替换，不需要一次性重写全部按钮，也不会产生第二套按钮外观。
 */

import type { ButtonHTMLAttributes, ReactNode } from 'react'

export type ButtonVariant = 'default' | 'primary' | 'danger'
export type ButtonSize = 'md' | 'sm'

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant
  size?: ButtonSize
  children?: ReactNode
}

export function buttonClass(variant: ButtonVariant = 'default', size: ButtonSize = 'md'): string {
  return [
    'bd-btn',
    size === 'sm' ? 'bd-btn--sm' : '',
    variant === 'primary' ? 'bd-btn--primary' : '',
    variant === 'danger' ? 'bd-btn--danger' : '',
  ]
    .filter(Boolean)
    .join(' ')
}

export function Button({
  variant = 'default',
  size = 'md',
  className = '',
  type = 'button',
  children,
  ...rest
}: ButtonProps) {
  const classes = [buttonClass(variant, size), className].filter(Boolean).join(' ')
  return (
    <button type={type} className={classes} {...rest}>
      {children}
    </button>
  )
}
