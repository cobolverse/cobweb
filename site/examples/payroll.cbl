      *> A payroll register: tables, COMPUTE ROUNDED and edited
      *> pictures, printed the way a 1970s line printer would.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. PAYROLL.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 EMP-COUNT        PIC 9     VALUE 5.
       01 EMPLOYEES.
          05 EMP OCCURS 5 TIMES.
             10 EMP-NAME   PIC X(12).
             10 EMP-HOURS  PIC 99V9.
             10 EMP-RATE   PIC 99V99.
       01 I                PIC 9.
       01 GROSS            PIC 9(5)V99.
       01 TAX              PIC 9(5)V99.
       01 NET              PIC 9(5)V99.
       01 TOTAL-GROSS      PIC 9(6)V99 VALUE 0.
       01 TOTAL-NET        PIC 9(6)V99 VALUE 0.
       01 GROSS-OUT        PIC $$,$$9.99.
       01 TAX-OUT          PIC $$,$$9.99.
       01 NET-OUT          PIC $$,$$9.99.
       01 TOTAL-OUT        PIC $$$,$$9.99.
       01 HOURS-OUT        PIC Z9.9.
       PROCEDURE DIVISION.
       MAIN-PARA.
           MOVE "HOPPER G"     TO EMP-NAME(1)
           MOVE 40.0           TO EMP-HOURS(1)
           MOVE 52.50          TO EMP-RATE(1)
           MOVE "BACKUS J"     TO EMP-NAME(2)
           MOVE 38.5           TO EMP-HOURS(2)
           MOVE 48.00          TO EMP-RATE(2)
           MOVE "SAMMET J"     TO EMP-NAME(3)
           MOVE 42.0           TO EMP-HOURS(3)
           MOVE 50.25          TO EMP-RATE(3)
           MOVE "BEMER B"      TO EMP-NAME(4)
           MOVE 35.0           TO EMP-HOURS(4)
           MOVE 45.75          TO EMP-RATE(4)
           MOVE "TOMPKINS H"   TO EMP-NAME(5)
           MOVE 40.0           TO EMP-HOURS(5)
           MOVE 39.90          TO EMP-RATE(5)
           DISPLAY "ACME DATA PROCESSING CO.     PAYROLL REGISTER"
           DISPLAY "============================================="
           DISPLAY "EMPLOYEE      HOURS      GROSS     TAX       NET"
           PERFORM PAY-ONE VARYING I FROM 1 BY 1 UNTIL I > EMP-COUNT
           DISPLAY "---------------------------------------------"
           MOVE TOTAL-GROSS TO TOTAL-OUT
           DISPLAY "TOTAL GROSS            " TOTAL-OUT
           MOVE TOTAL-NET TO TOTAL-OUT
           DISPLAY "TOTAL NET              " TOTAL-OUT
           STOP RUN.
       PAY-ONE.
           COMPUTE GROSS ROUNDED = EMP-HOURS(I) * EMP-RATE(I)
           COMPUTE TAX ROUNDED = GROSS * 0.22
           COMPUTE NET = GROSS - TAX
           ADD GROSS TO TOTAL-GROSS
           ADD NET TO TOTAL-NET
           MOVE EMP-HOURS(I) TO HOURS-OUT
           MOVE GROSS TO GROSS-OUT
           MOVE TAX TO TAX-OUT
           MOVE NET TO NET-OUT
           DISPLAY EMP-NAME(I) "  " HOURS-OUT " " GROSS-OUT " "
               TAX-OUT " " NET-OUT.
