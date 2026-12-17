import { cva } from 'class-variance-authority';

export { cva };

export const buttonVariants = cva(
  'inline-flex items-center justify-center gap-1.5 whitespace-nowrap rounded-xl text-[13.5px] font-medium transition-[color,background-color,border-color,box-shadow,transform] duration-150 disabled:pointer-events-none disabled:opacity-45 active:scale-[0.985] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:ring-offset-1 focus-visible:ring-offset-background [&_svg]:size-4 [&_svg]:shrink-0 select-none',
  {
    variants: {
      variant: {
        default: 'bg-primary text-primary-foreground shadow-sm hover:brightness-105',
        destructive: 'bg-destructive text-destructive-foreground shadow-sm hover:brightness-105',
        outline: 'border border-border bg-card text-foreground shadow-xs hover:bg-secondary/80',
        secondary: 'bg-secondary text-secondary-foreground hover:bg-secondary/80',
        ghost: 'text-muted-foreground hover:bg-secondary/80 hover:text-foreground',
        link: 'text-primary underline-offset-4 hover:underline',
        success: 'bg-success text-success-foreground shadow-sm hover:brightness-105',
        subtle: 'bg-accent text-accent-foreground hover:bg-accent/80',
      },
      size: {
        default: 'h-9 px-4 text-[13.5px]',
        sm: 'h-8 px-3 text-[13px] rounded-lg',
        lg: 'h-10 px-5 text-[14px]',
        icon: 'h-8 w-8 rounded-lg',
        'icon-sm': 'h-7 w-7 rounded-lg [&_svg]:size-3.5',
      },
    },
    defaultVariants: { variant: 'default', size: 'default' },
  }
);

export const inputClass =
  'flex h-9 w-full rounded-xl border border-input bg-card px-3 py-1.5 text-[13.5px] text-foreground shadow-2xs transition-[border-color,box-shadow,background-color] placeholder:text-muted-foreground/65 focus-visible:outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/18 disabled:cursor-not-allowed disabled:opacity-50';

export const textareaClass =
  'flex min-h-[76px] w-full rounded-xl border border-input bg-card px-3 py-2 text-[13.5px] text-foreground shadow-2xs transition-[border-color,box-shadow,background-color] placeholder:text-muted-foreground/65 focus-visible:outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/18 disabled:cursor-not-allowed disabled:opacity-50';
